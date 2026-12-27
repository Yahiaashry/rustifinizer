use rustifinizer_core::{
    ConstantIR, FieldIR, FunctionIR, ModuleIR, ParamIR, SourceLanguage, StructIR,
};

/// Parse a C or C++ source/header file into a structured `ModuleIR`.
pub fn parse_cpp(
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
    let mut is_entrypoint = false;

    let mut i = 0;
    let mut in_block_comment = false;

    while i < lines.len() {
        let cleaned = strip_cpp_comments(lines[i], &mut in_block_comment);
        let trimmed = cleaned.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Preprocessor directives
        if trimmed.starts_with('#') {
            if let Some(inc) = parse_include(trimmed) {
                if !imports.contains(&inc) {
                    imports.push(inc);
                }
            } else if let Some(c) = parse_define_constant(trimmed) {
                constants.push(c);
            }
            i += 1;
            continue;
        }

        // Class or struct definition (skip forward declarations like `class Foo;`)
        if is_class_or_struct_start(trimmed) && !trimmed.ends_with(';') {
            if let Some((s, next_i)) = parse_struct_or_class(&lines, i) {
                structs.push(s);
                i = next_i;
                continue;
            }
        }

        // Top-level const / constexpr declaration
        if (trimmed.starts_with("const ")
            || trimmed.starts_with("constexpr ")
            || trimmed.starts_with("static const ")
            || trimmed.starts_with("static constexpr "))
            && trimmed.ends_with(';')
            && !trimmed.contains('(')
        {
            if let Some(c) = parse_const_decl(trimmed) {
                constants.push(c);
                i += 1;
                continue;
            }
        }

        // Free function definition
        if looks_like_function_start(&lines, i, trimmed) {
            if let Some((func, next_i)) = parse_function(&lines, i, true) {
                if func.name == "main" {
                    is_entrypoint = true;
                }
                functions.push(func);
                i = next_i;
                continue;
            }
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
        routes: Vec::new(),
        is_entrypoint,
        raw_source: source.to_string(),
    }
}

fn parse_include(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix('#')?.trim().strip_prefix("include")?.trim();
    if let Some(inner) = rest.strip_prefix('<').and_then(|s| s.split('>').next()) {
        let inc = inner.trim();
        if !inc.is_empty() {
            return Some(inc.to_string());
        }
    } else if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.split('"').next()) {
        let inc = inner.trim();
        if !inc.is_empty() {
            return Some(inc.to_string());
        }
    }
    None
}

fn parse_define_constant(trimmed: &str) -> Option<ConstantIR> {
    let rest = trimmed.strip_prefix('#')?.trim().strip_prefix("define")?.trim();
    let mut parts = rest.splitn(2, char::is_whitespace);
    let name = parts.next()?.trim();
    let value = parts.next()?.trim();
    // Skip function-like macros `#define MAX(a, b) ...` and header guards with empty values
    if name.is_empty() || name.contains('(') || value.is_empty() {
        return None;
    }
    Some(ConstantIR {
        name: name.to_string(),
        source_type: None,
        value: value.to_string(),
    })
}

fn parse_const_decl(trimmed: &str) -> Option<ConstantIR> {
    let no_semi = trimmed.trim_end_matches(';').trim();
    let eq_idx = no_semi.find('=')?;
    let lhs = no_semi[..eq_idx].trim();
    let rhs = no_semi[eq_idx + 1..].trim();
    if rhs.is_empty() {
        return None;
    }
    let (ty, name) = split_type_and_name(lhs)?;
    Some(ConstantIR {
        name,
        source_type: Some(ty),
        value: rhs.to_string(),
    })
}

fn is_class_or_struct_start(trimmed: &str) -> bool {
    trimmed.starts_with("class ")
        || trimmed.starts_with("struct ")
        || trimmed.starts_with("typedef struct ")
}

fn parse_struct_or_class(lines: &[&str], start: usize) -> Option<(StructIR, usize)> {
    let mut header = String::new();
    let mut i = start;
    let mut found_brace = false;
    while i < lines.len() && i < start + 6 {
        let part = strip_line_comment(lines[i]).trim();
        if !header.is_empty() {
            header.push(' ');
        }
        header.push_str(part);
        if part.contains('{') {
            found_brace = true;
            break;
        }
        if part.ends_with(';') {
            return None;
        }
        i += 1;
    }
    if !found_brace {
        return None;
    }

    let is_struct = header.starts_with("struct ") || header.starts_with("typedef struct ");
    let before_brace = header.split('{').next().unwrap_or("").trim();
    let after_kw = before_brace
        .strip_prefix("typedef struct ")
        .or_else(|| before_brace.strip_prefix("struct "))
        .or_else(|| before_brace.strip_prefix("class "))
        .unwrap_or(before_brace)
        .trim();

    let (name, base_types) = if let Some((n, bases)) = after_kw.split_once(':') {
        let parsed_bases = bases
            .split(',')
            .map(|b| {
                b.trim()
                    .trim_start_matches("public ")
                    .trim_start_matches("private ")
                    .trim_start_matches("protected ")
                    .trim_start_matches("virtual ")
                    .trim()
                    .to_string()
            })
            .filter(|b| !b.is_empty())
            .collect();
        (n.split_whitespace().last().unwrap_or("").to_string(), parsed_bases)
    } else {
        (
            after_kw.split_whitespace().last().unwrap_or("").to_string(),
            Vec::new(),
        )
    };

    if name.is_empty() {
        return None;
    }

    let mut fields = Vec::new();
    let mut methods = Vec::new();
    let mut current_public = is_struct;
    let mut brace_depth = brace_delta(strip_line_comment(lines[i]));
    let mut cur = i + 1;
    let mut in_block_comment = false;

    while cur < lines.len() && brace_depth > 0 {
        let cleaned = strip_cpp_comments(lines[cur], &mut in_block_comment);
        let trimmed = cleaned.trim();

        if trimmed.is_empty() {
            cur += 1;
            continue;
        }

        // Check closing brace of struct/class
        if brace_depth == 1 && (trimmed.starts_with('}') || trimmed == "};") {
            cur += 1;
            break;
        }

        if brace_depth == 1 {
            match trimmed {
                "public:" => {
                    current_public = true;
                    cur += 1;
                    continue;
                }
                "private:" | "protected:" => {
                    current_public = false;
                    cur += 1;
                    continue;
                }
                _ => {}
            }

            // Member method definition
            if looks_like_function_start(lines, cur, trimmed) {
                if let Some((method, next_i)) = parse_function(lines, cur, current_public) {
                    methods.push(method);
                    cur = next_i;
                    continue;
                }
            }

            // Member field declaration
            if trimmed.ends_with(';')
                && !trimmed.contains('(')
                && !trimmed.starts_with("using ")
                && !trimmed.starts_with("typedef ")
                && !trimmed.starts_with("friend ")
            {
                if let Some(field) = parse_member_field(trimmed) {
                    fields.push(field);
                }
            }
        }

        brace_depth += brace_delta(trimmed);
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

fn parse_member_field(trimmed: &str) -> Option<FieldIR> {
    let no_semi = trimmed.trim_end_matches(';').trim();
    let (lhs, default_value) = if let Some(eq_idx) = no_semi.find('=') {
        (
            no_semi[..eq_idx].trim(),
            Some(no_semi[eq_idx + 1..].trim().to_string()),
        )
    } else {
        (no_semi, None)
    };
    let (ty, name) = split_type_and_name(lhs)?;
    Some(FieldIR {
        name,
        source_type: Some(ty),
        default_value,
    })
}

fn looks_like_function_start(lines: &[&str], idx: usize, trimmed: &str) -> bool {
    if !trimmed.contains('(') {
        return false;
    }
    let first_word = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    if matches!(
        first_word,
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "else"
            | "do"
            | "return"
            | "namespace"
            | "class"
            | "struct"
            | "enum"
            | "typedef"
            | "using"
            | "extern"
            | "delete"
    ) {
        return false;
    }
    if trimmed.ends_with(';') {
        return false;
    }
    // Check if '{' appears on this line or within the next few lines before a ';'
    for line in lines.iter().skip(idx).take(6) {
        let clean = strip_line_comment(line).trim();
        if clean.contains('{') {
            return true;
        }
        if clean.ends_with(';') {
            return false;
        }
    }
    false
}

fn parse_function(lines: &[&str], start: usize, default_public: bool) -> Option<(FunctionIR, usize)> {
    let mut header = String::new();
    let mut i = start;
    let mut found_brace = false;
    while i < lines.len() && i < start + 8 {
        let clean = strip_line_comment(lines[i]).trim();
        if !header.is_empty() {
            header.push(' ');
        }
        header.push_str(clean);
        if clean.contains('{') {
            found_brace = true;
            break;
        }
        i += 1;
    }
    if !found_brace {
        return None;
    }

    let brace_pos = header.find('{')?;
    let sig = header[..brace_pos].trim();
    let open_paren = sig.find('(')?;
    let close_paren = sig.rfind(')')?;
    if close_paren <= open_paren {
        return None;
    }

    let before_paren = sig[..open_paren].trim();
    let params_str = &sig[open_paren + 1..close_paren];

    let (return_type, name) = match split_type_and_name(before_paren) {
        Some((ty, n)) => (
            if ty.is_empty() { None } else { Some(ty) },
            n,
        ),
        None => {
            // Constructor / destructor without return type
            let n = before_paren.split_whitespace().last()?.trim().to_string();
            (None, n)
        }
    };

    if name.is_empty() {
        return None;
    }

    let is_public = default_public && !before_paren.contains("static ");
    let params = parse_cpp_params(params_str);

    // Collect body lines until matching '}'
    let mut body_lines = Vec::new();
    let mut depth = brace_delta(&header[brace_pos..]);
    let after_open = header[brace_pos + 1..].trim();
    if !after_open.is_empty() && after_open != "}" {
        let cleaned = after_open.trim_end_matches('}').trim();
        if !cleaned.is_empty() {
            body_lines.push(cleaned.to_string());
        }
    }

    let mut cur = i + 1;
    let mut in_block_comment = false;
    while cur < lines.len() && depth > 0 {
        let cleaned = strip_cpp_comments(lines[cur], &mut in_block_comment);
        let trimmed = cleaned.trim();
        let next_depth = depth + brace_delta(trimmed);
        if next_depth > 0 && !trimmed.is_empty() {
            body_lines.push(trimmed.to_string());
        } else if next_depth == 0 {
            let before_close = trimmed.trim_end_matches('}').trim();
            if !before_close.is_empty() {
                body_lines.push(before_close.to_string());
            }
        }
        depth = next_depth;
        cur += 1;
    }

    let line_start = start + 1;
    let line_end = cur.max(line_start);

    Some((
        FunctionIR {
            name,
            params,
            return_type,
            is_async: false,
            is_public,
            body_lines,
            doc: None,
            line_start,
            line_end,
        },
        cur,
    ))
}

fn parse_cpp_params(params_str: &str) -> Vec<ParamIR> {
    let trimmed = params_str.trim();
    if trimmed.is_empty() || trimmed == "void" {
        return Vec::new();
    }

    let mut params = Vec::new();
    for raw in split_top_level_commas(trimmed) {
        let p = raw.trim();
        if p.is_empty() || p == "..." {
            continue;
        }
        let (lhs, default_value) = if let Some(eq_idx) = p.find('=') {
            (p[..eq_idx].trim(), Some(p[eq_idx + 1..].trim().to_string()))
        } else {
            (p, None)
        };

        if let Some((ty, name)) = split_type_and_name(lhs) {
            params.push(ParamIR {
                name,
                source_type: Some(ty),
                default_value,
            });
        } else {
            params.push(ParamIR {
                name: format!("arg{}", params.len()),
                source_type: Some(lhs.to_string()),
                default_value,
            });
        }
    }
    params
}

fn split_type_and_name(decl: &str) -> Option<(String, String)> {
    let trimmed = decl.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip array suffix `arr[10]`
    let without_arr = if let Some(idx) = trimmed.find('[') {
        trimmed[..idx].trim()
    } else {
        trimmed
    };

    // Find the last identifier (allowing `::` for qualified method names like `Foo::bar`)
    let mut end = without_arr.len();
    let bytes = without_arr.as_bytes();
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 {
        let b = bytes[start - 1];
        if b.is_ascii_alphanumeric() || b == b'_' || b == b':' || b == b'~' {
            start -= 1;
        } else {
            break;
        }
    }
    if start == end {
        return None;
    }

    let name = without_arr[start..end].trim().to_string();
    let ty = without_arr[..start].trim().to_string();
    if ty.is_empty() {
        return None;
    }
    Some((ty, name))
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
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
            b'"' if !in_single => in_double = !in_double,
            b'\'' if !in_double => in_single = !in_single,
            b'/' if !in_single && !in_double && i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                return &line[..i];
            }
            _ => {}
        }
        i += 1;
    }
    line
}

fn strip_cpp_comments(line: &str, in_block_comment: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut in_double = false;
    let mut in_single = false;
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
        if ch == '\\' && (in_double || in_single) {
            out.push(ch);
            escape = true;
            i += 1;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            out.push(ch);
            i += 1;
            continue;
        }

        if !in_double && !in_single && ch == '/' && i + 1 < chars.len() {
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
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '{' if !in_single && !in_double => delta += 1,
            '}' if !in_single && !in_double => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth -= 1,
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
