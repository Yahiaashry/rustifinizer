use rustifinizer_core::{
    to_snake_case, ConstantIR, FieldIR, FunctionIR, ModuleIR, ParamIR, ResponseKind, RouteIR,
    SourceLanguage, StructIR,
};

/// Parse a JavaScript or TypeScript source file into a structured `ModuleIR`.
pub fn parse_js(
    relative_path: &str,
    module_name: &str,
    language: SourceLanguage,
    source: &str,
) -> ModuleIR {
    let lines: Vec<&str> = source.lines().collect();
    let mut imports = Vec::new();
    let mut structs = Vec::new();
    let mut functions = Vec::new();
    let mut constants = Vec::new();
    let mut routes = Vec::new();
    let mut is_entrypoint = false;

    let mut i = 0;
    let mut in_block_comment = false;

    while i < lines.len() {
        let cleaned = strip_js_comments(lines[i], &mut in_block_comment);
        let trimmed = cleaned.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Entrypoint detection
        if trimmed.contains(".listen(") || trimmed.contains("require.main === module") {
            is_entrypoint = true;
        }

        // ES6 imports
        if trimmed.starts_with("import ") {
            if let Some(mod_path) = extract_import_path(trimmed) {
                if !imports.contains(&mod_path) {
                    imports.push(mod_path);
                }
            }
            i += 1;
            continue;
        }

        // CommonJS require(...)
        if trimmed.contains("require(") {
            if let Some(mod_path) = extract_require_path(trimmed) {
                if !imports.contains(&mod_path) {
                    imports.push(mod_path);
                }
            }
            i += 1;
            continue;
        }

        // Express / Fastify route registration
        if let Some((route, next_i)) = try_parse_route(&lines, i, trimmed, relative_path) {
            routes.push(route);
            i = next_i;
            continue;
        }

        // Class declaration
        if is_class_decl(trimmed) {
            if let Some((cls, next_i)) = parse_class(&lines, i) {
                structs.push(cls);
                i = next_i;
                continue;
            }
        }

        // Function declaration: `[export [default]] [async] function name(...)`
        if is_function_decl(trimmed) {
            if let Some((func, next_i)) = parse_function_decl(&lines, i) {
                functions.push(func);
                i = next_i;
                continue;
            }
        }

        // Arrow function: `[export] const|let|var name = [async] (...) => ...`
        if is_arrow_function_decl(trimmed) {
            if let Some((func, next_i)) = parse_arrow_function(&lines, i) {
                functions.push(func);
                i = next_i;
                continue;
            }
        }

        // Top-level constant
        if let Some(constant) = parse_constant(trimmed) {
            constants.push(constant);
        }

        i += 1;
    }

    ModuleIR {
        relative_path: relative_path.to_string(),
        module_name: module_name.to_string(),
        language,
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

fn extract_import_path(trimmed: &str) -> Option<String> {
    if let Some(idx) = trimmed.find(" from ") {
        return extract_first_string(&trimmed[idx + " from ".len()..]);
    }
    extract_first_string(trimmed)
}

fn extract_require_path(trimmed: &str) -> Option<String> {
    let idx = trimmed.find("require(")?;
    extract_first_string(&trimmed[idx + "require(".len()..])
}

fn is_class_decl(trimmed: &str) -> bool {
    let stripped = strip_export_prefix(trimmed);
    stripped.starts_with("class ") || stripped.starts_with("abstract class ")
}

fn parse_class(lines: &[&str], start: usize) -> Option<(StructIR, usize)> {
    let header_clean = strip_line_comment(lines[start]).trim();
    let stripped = strip_export_prefix(header_clean);
    let after_kw = stripped
        .strip_prefix("abstract class ")
        .or_else(|| stripped.strip_prefix("class "))?
        .trim();

    let before_brace = after_kw.split('{').next().unwrap_or("").trim();
    let mut parts = before_brace.split_whitespace();
    let name = parts.next()?.trim().to_string();
    let mut base_types = Vec::new();
    while let Some(tok) = parts.next() {
        if tok == "extends" || tok == "implements" {
            if let Some(base) = parts.next() {
                base_types.push(base.trim_end_matches(',').to_string());
            }
        }
    }

    let mut fields: Vec<FieldIR> = Vec::new();
    let mut methods: Vec<FunctionIR> = Vec::new();
    let mut depth = brace_delta(header_clean);
    let mut cur = start + 1;
    let mut in_block_comment = false;

    while cur < lines.len() && depth > 0 {
        let cleaned = strip_js_comments(lines[cur], &mut in_block_comment);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            cur += 1;
            continue;
        }
        if depth == 1 && trimmed.starts_with('}') {
            cur += 1;
            break;
        }

        if depth == 1 {
            // Class method
            if looks_like_method(trimmed) {
                if let Some((method, next_i)) = parse_class_method(lines, cur) {
                    if method.name == "constructor" {
                        extract_this_fields(&method.body_lines, &mut fields);
                    }
                    methods.push(method);
                    cur = next_i;
                    continue;
                }
            }

            // Class field declaration
            if let Some(field) = parse_class_field(trimmed) {
                upsert_field(&mut fields, field);
            }
        }

        depth += brace_delta(trimmed);
        cur += 1;
    }

    Some((
        StructIR {
            name,
            fields,
            methods,
            base_types,
            doc: None,
            line_start: start + 1,
        },
        cur,
    ))
}

fn looks_like_method(trimmed: &str) -> bool {
    if !trimmed.contains('(') || !trimmed.contains(')') {
        return false;
    }
    let first = trimmed.split_whitespace().next().unwrap_or("");
    if matches!(first, "if" | "for" | "while" | "switch" | "catch" | "return") {
        return false;
    }
    trimmed.contains('{')
}

fn parse_class_method(lines: &[&str], start: usize) -> Option<(FunctionIR, usize)> {
    let clean = strip_line_comment(lines[start]).trim();
    let brace_pos = clean.find('{')?;
    let sig = clean[..brace_pos].trim();
    let open_paren = sig.find('(')?;
    let close_paren = find_matching_paren(sig, open_paren)?;

    let before_paren = sig[..open_paren].trim();
    let is_async = before_paren.split_whitespace().any(|w| w == "async");
    let is_public = !before_paren.split_whitespace().any(|w| w == "private");
    let name = before_paren
        .split_whitespace()
        .last()?
        .trim_start_matches('#')
        .to_string();

    let params = parse_js_params(&sig[open_paren + 1..close_paren]);
    let return_type = sig
        .get(close_paren + 1..)
        .map(|s| s.trim())
        .and_then(|s| s.strip_prefix(':'))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (body_lines, next_i) = collect_brace_body(lines, start, brace_pos);
    Some((
        FunctionIR {
            name,
            params,
            return_type,
            is_async,
            is_public,
            body_lines,
            doc: None,
            line_start: start + 1,
            line_end: next_i.max(start + 1),
        },
        next_i,
    ))
}

fn parse_class_field(trimmed: &str) -> Option<FieldIR> {
    if trimmed.contains('(') || trimmed.contains('{') {
        return None;
    }
    let clean = trimmed.trim_end_matches(';').trim();
    let clean = clean
        .strip_prefix("public ")
        .or_else(|| clean.strip_prefix("private "))
        .or_else(|| clean.strip_prefix("protected "))
        .or_else(|| clean.strip_prefix("readonly "))
        .or_else(|| clean.strip_prefix("static "))
        .unwrap_or(clean)
        .trim();

    let (lhs, default_value) = if let Some(eq) = clean.find('=') {
        (clean[..eq].trim(), Some(clean[eq + 1..].trim().to_string()))
    } else {
        (clean, None)
    };

    let (name, source_type) = if let Some(colon) = lhs.find(':') {
        (
            lhs[..colon].trim().trim_end_matches('?'),
            Some(lhs[colon + 1..].trim().to_string()),
        )
    } else {
        (lhs.trim_end_matches('?'), None)
    };

    if is_valid_ident(name) {
        Some(FieldIR {
            name: name.to_string(),
            source_type,
            default_value,
        })
    } else {
        None
    }
}

fn extract_this_fields(body_lines: &[String], fields: &mut Vec<FieldIR>) {
    for line in body_lines {
        let clean = line.trim().trim_end_matches(';');
        let Some(rest) = clean.strip_prefix("this.") else {
            continue;
        };
        if let Some(eq) = rest.find('=') {
            if rest[eq..].starts_with("==") {
                continue;
            }
            let name = rest[..eq].trim();
            let val = rest[eq + 1..].trim();
            if is_valid_ident(name) {
                upsert_field(
                    fields,
                    FieldIR {
                        name: name.to_string(),
                        source_type: None,
                        default_value: if val.is_empty() {
                            None
                        } else {
                            Some(val.to_string())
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

fn is_function_decl(trimmed: &str) -> bool {
    let stripped = strip_export_prefix(trimmed);
    stripped.starts_with("function ") || stripped.starts_with("async function ")
}

fn parse_function_decl(lines: &[&str], start: usize) -> Option<(FunctionIR, usize)> {
    let clean = strip_line_comment(lines[start]).trim();
    let is_exported = clean.starts_with("export ");
    let stripped = strip_export_prefix(clean);
    let (is_async, after_kw) = if let Some(r) = stripped.strip_prefix("async function ") {
        (true, r.trim())
    } else if let Some(r) = stripped.strip_prefix("function ") {
        (false, r.trim())
    } else {
        return None;
    };

    let open_paren = after_kw.find('(')?;
    let close_paren = find_matching_paren(after_kw, open_paren)?;
    let name = after_kw[..open_paren].trim().to_string();
    if name.is_empty() {
        return None;
    }

    let params = parse_js_params(&after_kw[open_paren + 1..close_paren]);
    let brace_pos = clean.find('{')?;
    let after_paren = after_kw[close_paren + 1..].split('{').next().unwrap_or("").trim();
    let return_type = after_paren
        .strip_prefix(':')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (body_lines, next_i) = collect_brace_body(lines, start, brace_pos);
    Some((
        FunctionIR {
            name,
            params,
            return_type,
            is_async,
            is_public: is_exported || !clean.starts_with('_'),
            body_lines,
            doc: None,
            line_start: start + 1,
            line_end: next_i.max(start + 1),
        },
        next_i,
    ))
}

fn is_arrow_function_decl(trimmed: &str) -> bool {
    let stripped = strip_export_prefix(trimmed);
    (stripped.starts_with("const ")
        || stripped.starts_with("let ")
        || stripped.starts_with("var "))
        && stripped.contains("=>")
}

fn parse_arrow_function(lines: &[&str], start: usize) -> Option<(FunctionIR, usize)> {
    let clean = strip_line_comment(lines[start]).trim();
    let is_exported = clean.starts_with("export ");
    let stripped = strip_export_prefix(clean);
    let after_kw = stripped
        .strip_prefix("const ")
        .or_else(|| stripped.strip_prefix("let "))
        .or_else(|| stripped.strip_prefix("var "))?
        .trim();

    let eq_idx = after_kw.find('=')?;
    let name_part = after_kw[..eq_idx].trim();
    let name = name_part.split(':').next()?.trim().to_string();
    if !is_valid_ident(&name) {
        return None;
    }

    let rhs = after_kw[eq_idx + 1..].trim();
    let arrow_idx = rhs.find("=>")?;
    let sig_part = rhs[..arrow_idx].trim();
    let is_async = sig_part.starts_with("async ") || sig_part.starts_with("async(");

    let (params, return_type) = if let Some(open) = sig_part.find('(') {
        let close = find_matching_paren(sig_part, open).unwrap_or(sig_part.len());
        let params = parse_js_params(&sig_part[open + 1..close]);
        let ret = sig_part
            .get(close + 1..)
            .map(|s| s.trim())
            .and_then(|s| s.strip_prefix(':'))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        (params, ret)
    } else {
        let single_param = sig_part.strip_prefix("async ").unwrap_or(sig_part).trim();
        let params = if is_valid_ident(single_param) {
            vec![ParamIR {
                name: single_param.to_string(),
                source_type: None,
                default_value: None,
            }]
        } else {
            Vec::new()
        };
        (params, None)
    };

    let after_arrow = rhs[arrow_idx + 2..].trim();
    let (body_lines, next_i) = if after_arrow.starts_with('{') {
        let brace_pos = clean.find("=>").and_then(|p| clean[p..].find('{').map(|o| p + o))?;
        collect_brace_body(lines, start, brace_pos)
    } else {
        let expr = after_arrow.trim_end_matches(';').trim().to_string();
        let body = if expr.is_empty() {
            Vec::new()
        } else {
            vec![format!("return {};", expr)]
        };
        (body, start + 1)
    };

    Some((
        FunctionIR {
            name,
            params,
            return_type,
            is_async,
            is_public: is_exported,
            body_lines,
            doc: None,
            line_start: start + 1,
            line_end: next_i.max(start + 1),
        },
        next_i,
    ))
}

fn parse_constant(trimmed: &str) -> Option<ConstantIR> {
    let stripped = strip_export_prefix(trimmed);
    let after_kw = stripped.strip_prefix("const ")?.trim();
    let no_semi = after_kw.trim_end_matches(';').trim();
    let eq_idx = no_semi.find('=')?;
    if no_semi[eq_idx..].starts_with("==") || no_semi.contains("=>") {
        return None;
    }

    let lhs = no_semi[..eq_idx].trim();
    let rhs = no_semi[eq_idx + 1..].trim();
    if rhs.is_empty() || rhs.contains("require(") || rhs.starts_with("express(") || rhs.starts_with("fastify(") {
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

fn try_parse_route(
    lines: &[&str],
    start: usize,
    trimmed: &str,
    source_file: &str,
) -> Option<(RouteIR, usize)> {
    // Match `<receiver>.<verb>('/path', ...)`
    let open_paren = trimmed.find('(')?;
    let callee = trimmed[..open_paren].trim();
    let (receiver, verb) = callee.rsplit_once('.')?;
    let receiver_name = receiver
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    let verb_lower = verb.trim().to_ascii_lowercase();

    let is_http_verb = matches!(
        verb_lower.as_str(),
        "get" | "post" | "put" | "delete" | "patch" | "head" | "options" | "all"
    );
    if !is_http_verb {
        return None;
    }

    let args_start = &trimmed[open_paren + 1..];
    let path = extract_first_string(args_start)?;

    // Avoid false positives like `map.get("key")`: require known web receiver OR path starting with '/' + comma
    let is_web_receiver = matches!(
        receiver_name.to_ascii_lowercase().as_str(),
        "app" | "router" | "fastify" | "server" | "api" | "route" | "expressapp" | "routes"
    );
    if !is_web_receiver && !(path.starts_with('/') && args_start.contains(',')) {
        return None;
    }

    // Collect the entire route registration block by tracking parens
    let mut body_lines = Vec::new();
    let mut paren_depth = paren_delta(trimmed);
    let mut cur = start + 1;
    let mut in_block_comment = false;

    // Check if the handler is a named identifier on the same line, e.g. `app.get('/users', listUsers);`
    let mut explicit_handler: Option<String> = None;
    if paren_depth <= 0 && !trimmed.contains('{') && !trimmed.contains("=>") {
        let inner = &trimmed[open_paren + 1..trimmed.rfind(')').unwrap_or(trimmed.len())];
        let args: Vec<&str> = inner.split(',').map(|a| a.trim()).collect();
        if let Some(last) = args.last() {
            let candidate = last.trim();
            if is_valid_ident(candidate) {
                explicit_handler = Some(candidate.to_string());
            }
        }
    } else {
        // Inline handler on same line or multi-line
        if let Some(brace) = trimmed.find('{') {
            let after = trimmed[brace + 1..].trim();
            let before_end = after.trim_end_matches("});").trim_end_matches('}').trim();
            if !before_end.is_empty() {
                body_lines.push(before_end.to_string());
            }
        }
        while cur < lines.len() && paren_depth > 0 {
            let cleaned = strip_js_comments(lines[cur], &mut in_block_comment);
            let t = cleaned.trim();
            let next_depth = paren_depth + paren_delta(t);
            if next_depth > 0 && !t.is_empty() {
                body_lines.push(t.to_string());
            } else if next_depth <= 0 {
                let stripped = t
                    .trim_end_matches(';')
                    .trim_end_matches(')')
                    .trim_end_matches('}')
                    .trim();
                if !stripped.is_empty() {
                    body_lines.push(stripped.to_string());
                }
            }
            paren_depth = next_depth;
            cur += 1;
        }
    }

    let handler_name = explicit_handler.unwrap_or_else(|| {
        let path_slug = if path == "/" {
            "index".to_string()
        } else {
            to_snake_case(&path)
        };
        format!("{}_{}", verb_lower, path_slug)
    });

    let (response_kind, template_or_asset) = detect_js_response_kind(&body_lines);

    Some((
        RouteIR {
            method: verb_lower.to_ascii_uppercase(),
            path,
            handler_name,
            source_file: source_file.to_string(),
            response_kind,
            template_or_asset,
            body_lines,
        },
        cur,
    ))
}

fn detect_js_response_kind(body_lines: &[String]) -> (ResponseKind, Option<String>) {
    for line in body_lines {
        if let Some(idx) = line.find(".render(") {
            let tmpl = extract_first_string(&line[idx + ".render(".len()..]);
            return (ResponseKind::Html, tmpl);
        }
        if let Some(idx) = line.find(".sendFile(") {
            let file = extract_last_string(&line[idx + ".sendFile(".len()..]);
            return (ResponseKind::StaticFile, file);
        }
        if line.contains(".redirect(") {
            return (ResponseKind::Redirect, None);
        }
        if line.contains(".json(") || line.contains("reply.send({") {
            return (ResponseKind::Json, None);
        }
        if let Some(idx) = line.find(".send(") {
            let after = &line[idx + ".send(".len()..];
            let lower = after.to_ascii_lowercase();
            if lower.contains("<html") || lower.contains("<!doctype") || lower.contains("<h1") {
                return (ResponseKind::Html, None);
            }
            if after.trim_start().starts_with('{') || after.trim_start().starts_with('[') {
                return (ResponseKind::Json, None);
            }
            return (ResponseKind::Text, None);
        }
    }
    (ResponseKind::Text, None)
}

fn collect_brace_body(lines: &[&str], start: usize, brace_pos: usize) -> (Vec<String>, usize) {
    let first_clean = strip_line_comment(lines[start]).trim();
    let mut body_lines = Vec::new();
    let mut depth = brace_delta(&first_clean[brace_pos..]);

    let after_open = first_clean[brace_pos + 1..].trim();
    if !after_open.is_empty() && after_open != "}" {
        let stripped = after_open.trim_end_matches('}').trim();
        if !stripped.is_empty() {
            body_lines.push(stripped.to_string());
        }
    }

    let mut cur = start + 1;
    let mut in_block_comment = false;
    while cur < lines.len() && depth > 0 {
        let cleaned = strip_js_comments(lines[cur], &mut in_block_comment);
        let trimmed = cleaned.trim();
        let next_depth = depth + brace_delta(trimmed);
        if next_depth > 0 && !trimmed.is_empty() {
            body_lines.push(trimmed.to_string());
        } else if next_depth == 0 {
            let before_close = trimmed.trim_end_matches(';').trim_end_matches('}').trim();
            if !before_close.is_empty() {
                body_lines.push(before_close.to_string());
            }
        }
        depth = next_depth;
        cur += 1;
    }

    (body_lines, cur)
}

fn parse_js_params(params_str: &str) -> Vec<ParamIR> {
    let mut params = Vec::new();
    for raw in split_top_level_commas(params_str) {
        let p = raw.trim();
        if p.is_empty() {
            continue;
        }
        let (lhs, default_value) = if let Some(eq) = p.find('=') {
            (p[..eq].trim(), Some(p[eq + 1..].trim().to_string()))
        } else {
            (p, None)
        };
        let (raw_name, source_type) = if let Some(colon) = lhs.find(':') {
            (
                lhs[..colon].trim(),
                Some(lhs[colon + 1..].trim().to_string()),
            )
        } else {
            (lhs, None)
        };
        let name = raw_name
            .trim_start_matches("...")
            .trim_end_matches('?')
            .trim();
        if !name.is_empty() {
            params.push(ParamIR {
                name: name.to_string(),
                source_type,
                default_value,
            });
        }
    }
    params
}

fn strip_export_prefix(s: &str) -> &str {
    let s = s.strip_prefix("export default ").unwrap_or(s);
    s.strip_prefix("export ").unwrap_or(s).trim()
}

fn extract_first_string(s: &str) -> Option<String> {
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' || ch == '`' {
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

fn extract_last_string(s: &str) -> Option<String> {
    let mut last = None;
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' || ch == '`' {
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
                    last = Some(out);
                    break;
                }
                out.push(c);
            }
        }
    }
    last
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut in_tick = false;
    let mut escape = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if escape {
            escape = false;
            i += 1;
            continue;
        }
        match bytes[i] {
            b'\\' => escape = true,
            b'"' if !in_single && !in_tick => in_double = !in_double,
            b'\'' if !in_double && !in_tick => in_single = !in_single,
            b'`' if !in_double && !in_single => in_tick = !in_tick,
            b'/' if !in_single && !in_double && !in_tick && i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                return &line[..i];
            }
            _ => {}
        }
        i += 1;
    }
    line
}

fn strip_js_comments(line: &str, in_block_comment: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut in_double = false;
    let mut in_single = false;
    let mut in_tick = false;
    let mut escape = false;

    while i < chars.len() {
        if *in_block_comment {
            if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        let ch = chars[i];
        if escape {
            out.push(ch);
            escape = false;
            i += 1;
            continue;
        }
        if ch == '\\' && (in_double || in_single || in_tick) {
            out.push(ch);
            escape = true;
            i += 1;
            continue;
        }
        if ch == '"' && !in_single && !in_tick {
            in_double = !in_double;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '\'' && !in_double && !in_tick {
            in_single = !in_single;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '`' && !in_double && !in_single {
            in_tick = !in_tick;
            out.push(ch);
            i += 1;
            continue;
        }

        if !in_double && !in_single && !in_tick && ch == '/' && i + 1 < chars.len() {
            if chars[i + 1] == '/' {
                break;
            }
            if chars[i + 1] == '*' {
                *in_block_comment = true;
                i += 2;
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }
    out
}

fn brace_delta(s: &str) -> i32 {
    let mut delta = 0;
    let mut in_double = false;
    let mut in_single = false;
    let mut in_tick = false;
    let mut escape = false;
    for ch in s.chars() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '"' if !in_single && !in_tick => in_double = !in_double,
            '\'' if !in_double && !in_tick => in_single = !in_single,
            '`' if !in_double && !in_single => in_tick = !in_tick,
            '{' if !in_single && !in_double && !in_tick => delta += 1,
            '}' if !in_single && !in_double && !in_tick => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn paren_delta(s: &str) -> i32 {
    let mut delta = 0;
    let mut in_double = false;
    let mut in_single = false;
    let mut in_tick = false;
    let mut escape = false;
    for ch in s.chars() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        match ch {
            '"' if !in_single && !in_tick => in_double = !in_double,
            '\'' if !in_double && !in_tick => in_single = !in_single,
            '`' if !in_double && !in_single => in_tick = !in_tick,
            '(' if !in_single && !in_double && !in_tick => delta += 1,
            ')' if !in_single && !in_double && !in_tick => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, ch) in s[open_idx..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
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
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => {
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

fn is_valid_ident(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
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
