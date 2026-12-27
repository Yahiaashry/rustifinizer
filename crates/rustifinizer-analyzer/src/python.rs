use rustifinizer_core::{
    ConstantIR, FieldIR, FunctionIR, ModuleIR, ParamIR, ResponseKind, RouteIR, SourceLanguage,
    StructIR,
};

/// Parse a Python source file into a structured `ModuleIR`.
pub fn parse_python(relative_path: &str, module_name: &str, source: &str) -> ModuleIR {
    let lines: Vec<&str> = source.lines().collect();
    let mut imports = Vec::new();
    let mut structs = Vec::new();
    let mut functions = Vec::new();
    let mut constants = Vec::new();
    let mut routes = Vec::new();
    let mut is_entrypoint = false;

    let mut pending_decorators: Vec<String> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();

        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }

        let indent = indent_of(raw);

        // Top-level entrypoint check: `if __name__ == "__main__":`
        if indent == 0 && is_main_guard(trimmed) {
            is_entrypoint = true;
            pending_decorators.clear();
            i += 1;
            continue;
        }

        // Top-level imports
        if indent == 0 && (trimmed.starts_with("import ") || trimmed.starts_with("from ")) {
            parse_import_line(trimmed, &mut imports);
            pending_decorators.clear();
            i += 1;
            continue;
        }

        // Top-level decorators
        if indent == 0 && trimmed.starts_with('@') {
            let (full_dec, next_i) = collect_balanced_statement(&lines, i);
            pending_decorators.push(full_dec);
            i = next_i;
            continue;
        }

        // Top-level class
        if indent == 0 && trimmed.starts_with("class ") {
            pending_decorators.clear();
            let (struct_ir, next_i) = parse_class(&lines, i);
            structs.push(struct_ir);
            i = next_i;
            continue;
        }

        // Top-level function (`def` or `async def`)
        if indent == 0 && (trimmed.starts_with("def ") || trimmed.starts_with("async def ")) {
            let (func_ir, next_i) = parse_function(&lines, i, false);
            let mut extracted_routes =
                extract_routes_from_decorators(&pending_decorators, &func_ir, relative_path);
            routes.append(&mut extracted_routes);
            pending_decorators.clear();
            functions.push(func_ir);
            i = next_i;
            continue;
        }

        // Top-level constant (`UPPER_CASE = ...` or `UPPER_CASE: Type = ...`)
        if indent == 0 {
            if let Some(constant) = parse_constant(trimmed) {
                constants.push(constant);
            }
            pending_decorators.clear();
        }

        i += 1;
    }

    ModuleIR {
        relative_path: relative_path.to_string(),
        module_name: module_name.to_string(),
        language: SourceLanguage::Python,
        line_count: lines.len(),
        imports,
        structs,
        functions,
        constants,
        routes,
        is_entrypoint,
        raw_source: source.to_string(),
    }
}

fn indent_of(line: &str) -> usize {
    let mut count = 0;
    for ch in line.chars() {
        match ch {
            ' ' => count += 1,
            '\t' => count += 4,
            _ => break,
        }
    }
    count
}

fn is_main_guard(trimmed: &str) -> bool {
    if !trimmed.starts_with("if ") {
        return false;
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    compact.starts_with("if__name__==\"__main__\":")
        || compact.starts_with("if__name__=='__main__':")
}

fn parse_import_line(trimmed: &str, imports: &mut Vec<String>) {
    let clean = strip_inline_comment(trimmed).trim();
    if let Some(rest) = clean.strip_prefix("from ") {
        if let Some((module, _)) = rest.split_once(" import ") {
            let m = module.trim();
            if !m.is_empty() && !imports.iter().any(|x| x == m) {
                imports.push(m.to_string());
            }
        }
    } else if let Some(rest) = clean.strip_prefix("import ") {
        for part in rest.split(',') {
            let m = part.trim().split_whitespace().next().unwrap_or("");
            if !m.is_empty() && !imports.iter().any(|x| x == m) {
                imports.push(m.to_string());
            }
        }
    }
}

fn collect_balanced_statement(lines: &[&str], start: usize) -> (String, usize) {
    let mut buf = String::new();
    let mut depth: i32 = 0;
    let mut i = start;
    while i < lines.len() {
        let part = lines[i].trim();
        if !buf.is_empty() {
            buf.push(' ');
        }
        buf.push_str(part);
        depth += bracket_delta(part);
        i += 1;
        if depth <= 0 {
            break;
        }
    }
    (buf, i)
}

fn bracket_delta(s: &str) -> i32 {
    let mut delta = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_escape = false;
    for ch in s.chars() {
        if prev_escape {
            prev_escape = false;
            continue;
        }
        if ch == '\\' {
            prev_escape = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => break,
            '(' | '[' | '{' if !in_single && !in_double => delta += 1,
            ')' | ']' | '}' if !in_single && !in_double => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn parse_class(lines: &[&str], start: usize) -> (StructIR, usize) {
    let class_indent = indent_of(lines[start]);
    let header_line = strip_inline_comment(lines[start]).trim();
    let rest = header_line.strip_prefix("class ").unwrap_or(header_line).trim();

    let (name, base_types) = if let Some(open) = rest.find('(') {
        let cls_name = rest[..open].trim().to_string();
        let close = rest.rfind(')').unwrap_or(rest.len());
        let bases_str = &rest[open + 1..close];
        let bases = split_top_level_commas(bases_str)
            .into_iter()
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty())
            .collect();
        (cls_name, bases)
    } else {
        let cls_name = rest.trim_end_matches(':').trim().to_string();
        (cls_name, Vec::new())
    };

    let mut fields: Vec<FieldIR> = Vec::new();
    let mut methods: Vec<FunctionIR> = Vec::new();
    let mut doc: Option<String> = None;

    let mut i = start + 1;
    let mut first_stmt = true;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        let ind = indent_of(raw);
        if ind <= class_indent {
            break;
        }

        if first_stmt {
            first_stmt = false;
            if let Some((d, next_i)) = try_parse_docstring(lines, i) {
                doc = Some(d);
                i = next_i;
                continue;
            }
        }

        // Skip method decorators inside class
        if trimmed.starts_with('@') {
            let (_, next_i) = collect_balanced_statement(lines, i);
            i = next_i;
            continue;
        }

        // Method definition
        if trimmed.starts_with("def ") || trimmed.starts_with("async def ") {
            let (method, next_i) = parse_function(lines, i, true);
            // Scan method body for `self.<field> = ...` or `self.<field>: <type> = ...`
            extract_self_fields(&method.body_lines, &mut fields);
            methods.push(method);
            i = next_i;
            continue;
        }

        // Class-level annotated field: `x: int = 0` or `x: str`
        if let Some(field) = parse_class_field(trimmed) {
            upsert_field(&mut fields, field);
        }

        i += 1;
    }

    (
        StructIR {
            name,
            fields,
            methods,
            base_types,
            doc,
            line_start: start + 1,
        },
        i,
    )
}

fn parse_class_field(trimmed: &str) -> Option<FieldIR> {
    let clean = strip_inline_comment(trimmed).trim();
    if clean.is_empty()
        || clean.starts_with("return ")
        || clean.starts_with("if ")
        || clean.starts_with("for ")
        || clean.starts_with("while ")
        || clean == "pass"
        || clean == "..."
    {
        return None;
    }
    // Annotated field: `name: Type` or `name: Type = default`
    if let Some(colon_idx) = clean.find(':') {
        let name = clean[..colon_idx].trim();
        if !is_valid_ident(name) {
            return None;
        }
        let after = clean[colon_idx + 1..].trim();
        let (ty, default_val) = if let Some(eq_idx) = find_top_level_char(after, '=') {
            let t = after[..eq_idx].trim();
            let d = after[eq_idx + 1..].trim();
            (
                if t.is_empty() { None } else { Some(t.to_string()) },
                if d.is_empty() { None } else { Some(d.to_string()) },
            )
        } else {
            (
                if after.is_empty() {
                    None
                } else {
                    Some(after.to_string())
                },
                None,
            )
        };
        return Some(FieldIR {
            name: name.to_string(),
            source_type: ty,
            default_value: default_val,
        });
    }
    None
}

fn extract_self_fields(body_lines: &[String], fields: &mut Vec<FieldIR>) {
    for line in body_lines {
        let clean = strip_inline_comment(line).trim();
        let Some(rest) = clean.strip_prefix("self.") else {
            continue;
        };
        // Handle `self.x: int = 5` or `self.x = 5`
        if let Some(eq_idx) = find_top_level_char(rest, '=') {
            // Avoid `self.x == ...` or `self.x += ...`
            if rest[eq_idx..].starts_with("==") {
                continue;
            }
            let lhs = rest[..eq_idx].trim();
            if lhs.ends_with('+')
                || lhs.ends_with('-')
                || lhs.ends_with('*')
                || lhs.ends_with('/')
                || lhs.ends_with('!')
                || lhs.ends_with('<')
                || lhs.ends_with('>')
            {
                continue;
            }
            let rhs = rest[eq_idx + 1..].trim();
            let (name, source_type) = if let Some(colon) = lhs.find(':') {
                (
                    lhs[..colon].trim(),
                    Some(lhs[colon + 1..].trim().to_string()),
                )
            } else {
                (lhs, None)
            };
            if is_valid_ident(name) {
                upsert_field(
                    fields,
                    FieldIR {
                        name: name.to_string(),
                        source_type,
                        default_value: if rhs.is_empty() {
                            None
                        } else {
                            Some(rhs.to_string())
                        },
                    },
                );
            }
        }
    }
}

fn upsert_field(fields: &mut Vec<FieldIR>, new_field: FieldIR) {
    if let Some(existing) = fields.iter_mut().find(|f| f.name == new_field.name) {
        if existing.source_type.is_none() && new_field.source_type.is_some() {
            existing.source_type = new_field.source_type;
        }
        if existing.default_value.is_none() && new_field.default_value.is_some() {
            existing.default_value = new_field.default_value;
        }
    } else {
        fields.push(new_field);
    }
}

fn parse_function(lines: &[&str], start: usize, is_method: bool) -> (FunctionIR, usize) {
    let fn_indent = indent_of(lines[start]);
    let line_start = start + 1;

    // Collect full signature (may span multiple lines until closing ')' and ':')
    let mut sig = String::new();
    let mut i = start;
    let mut paren_depth: i32 = 0;
    let mut saw_paren = false;
    while i < lines.len() {
        let part = strip_inline_comment(lines[i]).trim();
        if !sig.is_empty() {
            sig.push(' ');
        }
        sig.push_str(part);
        for ch in part.chars() {
            if ch == '(' {
                paren_depth += 1;
                saw_paren = true;
            } else if ch == ')' {
                paren_depth -= 1;
            }
        }
        i += 1;
        if saw_paren && paren_depth <= 0 && part.ends_with(':') {
            break;
        }
        if i - start > 30 {
            break;
        }
    }

    let (is_async, after_kw) = if let Some(r) = sig.strip_prefix("async def ") {
        (true, r.trim())
    } else if let Some(r) = sig.strip_prefix("def ") {
        (false, r.trim())
    } else {
        (false, sig.as_str())
    };

    let open_paren = after_kw.find('(').unwrap_or(after_kw.len());
    let name = after_kw[..open_paren].trim().to_string();

    let (params, return_type) = if open_paren < after_kw.len() {
        let close_paren = find_matching_paren(after_kw, open_paren).unwrap_or(after_kw.len());
        let params_str = &after_kw[open_paren + 1..close_paren];
        let params = parse_params(params_str, is_method);

        let tail = after_kw
            .get(close_paren + 1..)
            .unwrap_or("")
            .trim()
            .trim_end_matches(':')
            .trim();
        let ret = tail
            .strip_prefix("->")
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        (params, ret)
    } else {
        (Vec::new(), None)
    };

    // Collect body lines
    let mut body_lines = Vec::new();
    let mut doc: Option<String> = None;
    let mut first_stmt = true;
    let mut last_body_line = i;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        let ind = indent_of(raw);
        if ind <= fn_indent {
            break;
        }

        if first_stmt {
            first_stmt = false;
            if let Some((d, next_i)) = try_parse_docstring(lines, i) {
                doc = Some(d);
                last_body_line = next_i;
                i = next_i;
                continue;
            }
        }

        body_lines.push(trimmed.to_string());
        last_body_line = i + 1;
        i += 1;
    }

    let is_public = !name.starts_with('_');

    (
        FunctionIR {
            name,
            params,
            return_type,
            is_async,
            is_public,
            body_lines,
            doc,
            line_start,
            line_end: last_body_line.max(line_start),
        },
        i,
    )
}

fn parse_params(params_str: &str, is_method: bool) -> Vec<ParamIR> {
    let mut params = Vec::new();
    for raw_param in split_top_level_commas(params_str) {
        let p = raw_param.trim();
        if p.is_empty() || p == "*" || p == "/" {
            continue;
        }

        let (lhs, default_value) = if let Some(eq_idx) = find_top_level_char(p, '=') {
            (
                p[..eq_idx].trim(),
                Some(p[eq_idx + 1..].trim().to_string()),
            )
        } else {
            (p, None)
        };

        let (raw_name, source_type) = if let Some(colon_idx) = find_top_level_char(lhs, ':') {
            (
                lhs[..colon_idx].trim(),
                Some(lhs[colon_idx + 1..].trim().to_string()),
            )
        } else {
            (lhs, None)
        };

        let name = raw_name.trim_start_matches('*').trim();
        if name.is_empty() {
            continue;
        }
        if is_method && (name == "self" || name == "cls") && params.is_empty() {
            continue;
        }

        params.push(ParamIR {
            name: name.to_string(),
            source_type,
            default_value,
        });
    }
    params
}

fn try_parse_docstring(lines: &[&str], start: usize) -> Option<(String, usize)> {
    let trimmed = lines[start].trim();
    let quote = if trimmed.starts_with("\"\"\"") {
        "\"\"\""
    } else if trimmed.starts_with("'''") {
        "'''"
    } else {
        return None;
    };

    let after_open = &trimmed[3..];
    if let Some(end_idx) = after_open.find(quote) {
        return Some((after_open[..end_idx].trim().to_string(), start + 1));
    }

    let mut doc_lines = Vec::new();
    if !after_open.trim().is_empty() {
        doc_lines.push(after_open.trim().to_string());
    }
    let mut i = start + 1;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some(end_idx) = line.find(quote) {
            let before = line[..end_idx].trim();
            if !before.is_empty() {
                doc_lines.push(before.to_string());
            }
            return Some((doc_lines.join("\n"), i + 1));
        }
        doc_lines.push(line.to_string());
        i += 1;
    }
    Some((doc_lines.join("\n"), i))
}

fn parse_constant(trimmed: &str) -> Option<ConstantIR> {
    let clean = strip_inline_comment(trimmed).trim();
    let eq_idx = find_top_level_char(clean, '=')?;
    if clean[eq_idx..].starts_with("==") {
        return None;
    }
    let lhs = clean[..eq_idx].trim();
    let rhs = clean[eq_idx + 1..].trim();
    if rhs.is_empty() {
        return None;
    }

    let (name, source_type) = if let Some(colon) = lhs.find(':') {
        (
            lhs[..colon].trim(),
            Some(lhs[colon + 1..].trim().to_string()),
        )
    } else {
        (lhs, None)
    };

    if is_upper_constant_name(name) {
        Some(ConstantIR {
            name: name.to_string(),
            source_type,
            value: rhs.to_string(),
        })
    } else {
        None
    }
}

fn is_upper_constant_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut has_upper = false;
    for (idx, ch) in name.chars().enumerate() {
        if idx == 0 && ch.is_ascii_digit() {
            return false;
        }
        if ch.is_ascii_uppercase() {
            has_upper = true;
        } else if !ch.is_ascii_digit() && ch != '_' {
            return false;
        }
    }
    has_upper
}

fn extract_routes_from_decorators(
    decorators: &[String],
    func: &FunctionIR,
    source_file: &str,
) -> Vec<RouteIR> {
    let mut routes = Vec::new();

    for dec in decorators {
        let Some(rest) = dec.strip_prefix('@') else {
            continue;
        };
        let Some(open) = rest.find('(') else {
            continue;
        };
        let target = rest[..open].trim();
        let Some((_obj, verb)) = target.rsplit_once('.') else {
            continue;
        };
        let verb_lower = verb.trim().to_ascii_lowercase();
        let is_route_verb = matches!(
            verb_lower.as_str(),
            "route" | "get" | "post" | "put" | "delete" | "patch" | "head" | "options"
        );
        if !is_route_verb {
            continue;
        }

        let close = rest.rfind(')').unwrap_or(rest.len());
        let args = &rest[open + 1..close];
        let Some(path) = extract_first_string_literal(args) else {
            continue;
        };

        let methods = if verb_lower == "route" {
            extract_methods_list(args).unwrap_or_else(|| vec!["GET".to_string()])
        } else {
            vec![verb_lower.to_ascii_uppercase()]
        };

        let (response_kind, template_or_asset) =
            detect_python_response_kind(&func.body_lines, func.return_type.as_deref());

        for method in methods {
            routes.push(RouteIR {
                method,
                path: path.clone(),
                handler_name: func.name.clone(),
                source_file: source_file.to_string(),
                response_kind: response_kind.clone(),
                template_or_asset: template_or_asset.clone(),
                body_lines: func.body_lines.clone(),
            });
        }
    }

    routes
}

fn extract_methods_list(args: &str) -> Option<Vec<String>> {
    let idx = args.find("methods")?;
    let after = &args[idx + "methods".len()..];
    let bracket_start = after.find('[')?;
    let bracket_end = after[bracket_start..].find(']')?;
    let inner = &after[bracket_start + 1..bracket_start + bracket_end];
    let mut methods = Vec::new();
    for item in inner.split(',') {
        if let Some(m) = extract_first_string_literal(item) {
            methods.push(m.to_ascii_uppercase());
        }
    }
    if methods.is_empty() {
        None
    } else {
        Some(methods)
    }
}

fn detect_python_response_kind(
    body_lines: &[String],
    return_type: Option<&str>,
) -> (ResponseKind, Option<String>) {
    for line in body_lines {
        if let Some(idx) = line.find("render_template(") {
            let tmpl = extract_first_string_literal(&line[idx + "render_template(".len()..]);
            return (ResponseKind::Html, tmpl);
        }
        if let Some(idx) = line.find("TemplateResponse(") {
            let tmpl = extract_first_string_literal(&line[idx + "TemplateResponse(".len()..]);
            return (ResponseKind::Html, tmpl);
        }
        if line.contains("HTMLResponse(") {
            return (ResponseKind::Html, None);
        }
        if let Some(idx) = line.find("send_file(") {
            let file = extract_first_string_literal(&line[idx + "send_file(".len()..]);
            return (ResponseKind::StaticFile, file);
        }
        if let Some(idx) = line.find("send_from_directory(") {
            let args = &line[idx + "send_from_directory(".len()..];
            let parts = split_top_level_commas(args);
            let file = parts
                .get(1)
                .and_then(|p| extract_first_string_literal(p))
                .or_else(|| extract_first_string_literal(args));
            return (ResponseKind::StaticFile, file);
        }
        if let Some(idx) = line.find("FileResponse(") {
            let file = extract_first_string_literal(&line[idx + "FileResponse(".len()..]);
            return (ResponseKind::StaticFile, file);
        }
        if line.contains("redirect(") || line.contains("RedirectResponse(") {
            return (ResponseKind::Redirect, None);
        }
        if line.contains("jsonify(") || line.contains("JSONResponse(") {
            return (ResponseKind::Json, None);
        }
        let trimmed = line.trim();
        if trimmed.starts_with("return {") || trimmed.starts_with("return{") {
            return (ResponseKind::Json, None);
        }
    }

    if let Some(rt) = return_type {
        let lower = rt.to_ascii_lowercase();
        if lower.contains("dict") || lower.contains("list") || lower.contains("json") {
            return (ResponseKind::Json, None);
        }
        if lower.contains("html") {
            return (ResponseKind::Html, None);
        }
    }

    (ResponseKind::Text, None)
}

fn extract_first_string_literal(s: &str) -> Option<String> {
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut out = String::new();
            let mut escape = false;
            for c in chars.by_ref() {
                if escape {
                    out.push(c);
                    escape = false;
                    continue;
                }
                if c == '\\' {
                    escape = true;
                    continue;
                }
                if c == quote {
                    return Some(out);
                }
                out.push(c);
            }
        }
    }
    None
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for (i, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return &line[..i],
            _ => {}
        }
    }
    line
}

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for (i, ch) in s[open_idx..].char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '(' if !in_single && !in_double => depth += 1,
            ')' if !in_single && !in_double => {
                depth -= 1;
                if depth == 0 {
                    return Some(open_idx + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let mut start = 0;

    for (i, ch) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '(' | '[' | '{' if !in_single && !in_double => depth += 1,
            ')' | ']' | '}' if !in_single && !in_double => depth -= 1,
            ',' if depth == 0 && !in_single && !in_double => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        parts.push(&s[start..]);
    }
    parts
}

fn find_top_level_char(s: &str, target: char) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;

    for (i, ch) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '(' | '[' | '{' if !in_single && !in_double => depth += 1,
            ')' | ']' | '}' if !in_single && !in_double => depth -= 1,
            c if c == target && depth == 0 && !in_single && !in_double => return Some(i),
            _ => {}
        }
    }
    None
}

fn is_valid_ident(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
