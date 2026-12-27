use crate::types::{
    default_value_for_type, infer_type_from_literal, is_float_type, is_int_type, is_numeric_type,
    map_return_type, map_type, TypeContext,
};
use rustifinizer_core::{
    escape_rust_keyword, to_pascal_case, to_snake_case, ConstantIR, FunctionIR, ModuleIR,
    SourceLanguage, StructIR,
};
use std::collections::{BTreeMap, HashSet};

/// Output of translating a single `ModuleIR` into a Rust `.rs` source file.
#[derive(Debug, Clone)]
pub struct TranslatedModule {
    pub rust_source: String,
    pub structs_generated: usize,
    pub functions_generated: usize,
    pub generated_struct_names: Vec<String>,
    pub generated_fn_names: Vec<(String, Vec<(String, String)>, String)>,
}

/// Translate an entire `ModuleIR` into a valid, compiling Rust source file.
pub fn translate_module(module: &ModuleIR, ctx: &TypeContext) -> TranslatedModule {
    let mut out = String::new();
    out.push_str(&format!(
        "//! Translated from `{}` ({})\n",
        module.relative_path,
        module.language.as_str()
    ));
    out.push_str("#![allow(dead_code, unused_variables, unused_mut, unused_parens)]\n\n");

    let mut structs_generated = 0usize;
    let mut functions_generated = 0usize;
    let mut generated_struct_names = Vec::new();
    let mut generated_fn_names = Vec::new();

    // 1. Constants
    let mut seen_consts = HashSet::new();
    for c in &module.constants {
        let cname = sanitize_const_name(&c.name);
        if seen_consts.insert(cname.clone()) {
            out.push_str(&translate_constant(c, &cname));
            out.push('\n');
        }
    }
    if !seen_consts.is_empty() {
        out.push('\n');
    }

    // 2. Structs / Classes
    let mut seen_structs = HashSet::new();
    for s in &module.structs {
        let sname = to_pascal_case(&s.name);
        if seen_structs.insert(sname.clone()) {
            let (code, method_count) = translate_struct(s, &sname, &module.language, ctx);
            out.push_str(&code);
            out.push('\n');
            structs_generated += 1;
            functions_generated += method_count;
            generated_struct_names.push(sname);
        }
    }

    // 3. Top-level functions
    let mut seen_fns = HashSet::new();
    for f in &module.functions {
        let base_name = to_snake_case(&f.name);
        let fname = unique_name(&base_name, &mut seen_fns);
        let (code, params_sig, ret_ty) = translate_function(f, &fname, &module.language, ctx, None);
        out.push_str(&code);
        out.push('\n');
        functions_generated += 1;
        generated_fn_names.push((fname, params_sig, ret_ty));
    }

    if structs_generated == 0 && functions_generated == 0 && seen_consts.is_empty() {
        out.push_str("/// Placeholder entrypoint for module with no extracted top-level symbols.\n");
        out.push_str("pub fn module_info() -> &'static str {\n");
        out.push_str(&format!("    \"{}\"\n", escape_str_literal(&module.relative_path)));
        out.push_str("}\n");
    }

    TranslatedModule {
        rust_source: out,
        structs_generated,
        functions_generated,
        generated_struct_names,
        generated_fn_names,
    }
}

fn sanitize_const_name(raw: &str) -> String {
    let snake = to_snake_case(raw);
    let upper = snake.to_ascii_uppercase();
    if upper.is_empty() {
        "CONST_ITEM".to_string()
    } else if upper.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        format!("C_{}", upper)
    } else {
        upper
    }
}

fn translate_constant(c: &ConstantIR, cname: &str) -> String {
    let val = c.value.trim();
    if val == "true" || val == "True" {
        return format!("pub const {}: bool = true;", cname);
    }
    if val == "false" || val == "False" {
        return format!("pub const {}: bool = false;", cname);
    }
    if let Ok(n) = val.parse::<i64>() {
        return format!("pub const {}: i64 = {};", cname, n);
    }
    if val.contains('.') {
        if let Ok(f) = val.parse::<f64>() {
            if f.is_finite() {
                return format!("pub const {}: f64 = {:?};", cname, f);
            }
        }
    }
    let unquoted = strip_quotes(val);
    format!(
        "pub const {}: &str = \"{}\";",
        cname,
        escape_str_literal(unquoted)
    )
}

fn translate_struct(
    s: &StructIR,
    sname: &str,
    lang: &SourceLanguage,
    ctx: &TypeContext,
) -> (String, usize) {
    let mut out = String::new();
    if let Some(doc) = &s.doc {
        for line in doc.lines() {
            out.push_str(&format!("/// {}\n", line.trim()));
        }
    } else {
        out.push_str(&format!(
            "/// Translated from source class/struct `{}`.\n",
            s.name
        ));
    }
    out.push_str("#[derive(Debug, Clone, PartialEq, Default)]\n");
    out.push_str(&format!("pub struct {} {{\n", sname));

    let mut fields: Vec<(String, String)> = Vec::new();
    let mut seen_fields = HashSet::new();
    for field in &s.fields {
        let fname = unique_name(&to_snake_case(&field.name), &mut seen_fields);
        let ftype = if field.source_type.is_some() {
            map_type(field.source_type.as_deref(), Some(ctx))
        } else if let Some(def) = &field.default_value {
            infer_type_from_literal(def)
        } else {
            "String".to_string()
        };
        out.push_str(&format!("    pub {}: {},\n", fname, ftype));
        fields.push((fname, ftype));
    }
    out.push_str("}\n\n");

    let mut field_types: BTreeMap<String, String> = BTreeMap::new();
    for (n, t) in &fields {
        field_types.insert(n.clone(), t.clone());
    }

    out.push_str(&format!("impl {} {{\n", sname));

    // Constructor `new`
    let ctor_params: Vec<String> = fields
        .iter()
        .map(|(n, t)| format!("{}: {}", n, t))
        .collect();
    out.push_str(&format!("    pub fn new({}) -> Self {{\n", ctor_params.join(", ")));
    if fields.is_empty() {
        out.push_str("        Self {}\n");
    } else {
        let field_inits: Vec<String> = fields.iter().map(|(n, _)| n.clone()).collect();
        out.push_str(&format!("        Self {{ {} }}\n", field_inits.join(", ")));
    }
    out.push_str("    }\n");

    // Methods
    let mut seen_methods = HashSet::new();
    seen_methods.insert("new".to_string());
    let mut method_count = 0usize;

    for m in &s.methods {
        let raw_name = m.name.trim();
        // Skip constructors and destructors already represented by `new` / `Drop`
        if raw_name == "__init__"
            || raw_name == "constructor"
            || raw_name == s.name
            || raw_name.starts_with('~')
        {
            continue;
        }
        let mname = unique_name(&to_snake_case(raw_name), &mut seen_methods);
        let (method_code, _, _) = translate_function(m, &mname, lang, ctx, Some(&field_types));
        for line in method_code.lines() {
            if line.is_empty() {
                out.push('\n');
            } else {
                out.push_str("    ");
                out.push_str(line);
                out.push('\n');
            }
        }
        method_count += 1;
    }

    out.push_str("}\n");
    (out, method_count)
}

fn translate_function(
    f: &FunctionIR,
    fname: &str,
    lang: &SourceLanguage,
    ctx: &TypeContext,
    self_fields: Option<&BTreeMap<String, String>>,
) -> (String, Vec<(String, String)>, String) {
    let mut out = String::new();
    if let Some(doc) = &f.doc {
        for line in doc.lines() {
            out.push_str(&format!("/// {}\n", line.trim()));
        }
    }

    let mut params_sig: Vec<(String, String)> = Vec::new();
    let mut seen_params = HashSet::new();
    for p in &f.params {
        let raw_p = p.name.trim();
        if self_fields.is_some() && matches!(raw_p, "self" | "cls" | "this") {
            continue;
        }
        if raw_p.is_empty() || raw_p.starts_with('*') || raw_p == "..." {
            continue;
        }
        let pname = unique_name(&to_snake_case(raw_p), &mut seen_params);
        let ptype = if p.source_type.is_some() {
            map_type(p.source_type.as_deref(), Some(ctx))
        } else if let Some(def) = &p.default_value {
            infer_type_from_literal(def)
        } else {
            "String".to_string()
        };
        params_sig.push((pname, ptype));
    }

    let ret_ty = map_return_type(f.return_type.as_deref(), Some(ctx));

    let mut env: BTreeMap<String, String> = BTreeMap::new();
    for (pname, ptype) in &params_sig {
        env.insert(pname.clone(), ptype.clone());
    }

    let (body_lines, needs_mut_self) =
        translate_body(&f.body_lines, lang, &env, self_fields, &ret_ty);

    let mut sig_parts: Vec<String> = Vec::new();
    if self_fields.is_some() {
        if needs_mut_self {
            sig_parts.push("&mut self".to_string());
        } else {
            sig_parts.push("&self".to_string());
        }
    }
    for (pname, ptype) in &params_sig {
        sig_parts.push(format!("{}: {}", pname, ptype));
    }

    let ret_clause = if ret_ty == "()" {
        String::new()
    } else {
        format!(" -> {}", ret_ty)
    };

    out.push_str(&format!(
        "pub fn {}({}){} {{\n",
        fname,
        sig_parts.join(", "),
        ret_clause
    ));
    for line in body_lines {
        out.push_str("    ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("}\n");

    (out, params_sig, ret_ty)
}

/// Attempt deterministic 1-to-1 statement translation. If any statement cannot be
/// translated with guaranteed Rust type/syntax safety, fall back cleanly while
/// preserving all original source lines as comments.
fn translate_body(
    raw_lines: &[String],
    lang: &SourceLanguage,
    initial_env: &BTreeMap<String, String>,
    self_fields: Option<&BTreeMap<String, String>>,
    ret_ty: &str,
) -> (Vec<String>, bool) {
    let meaningful: Vec<&str> = raw_lines
        .iter()
        .map(|l| l.as_str())
        .filter(|l| !l.trim().is_empty())
        .collect();

    if meaningful.is_empty() {
        let mut out = Vec::new();
        if ret_ty != "()" {
            out.push(default_value_for_type(ret_ty));
        }
        return (out, false);
    }

    if let Some((translated, needs_mut_self)) =
        try_translate_statements(&meaningful, lang, initial_env, self_fields, ret_ty)
    {
        return (translated, needs_mut_self);
    }

    // Safe fallback: preserve original source in comments and return a type-safe default.
    let mut fallback = Vec::new();
    fallback.push(format!(
        "// Original {} body preserved for manual/LLM refinement:",
        lang.as_str()
    ));
    for line in &meaningful {
        fallback.push(format!("// {}", line.trim_end()));
    }
    if ret_ty != "()" {
        fallback.push(default_value_for_type(ret_ty));
    }
    (fallback, false)
}

fn try_translate_statements(
    lines: &[&str],
    lang: &SourceLanguage,
    initial_env: &BTreeMap<String, String>,
    self_fields: Option<&BTreeMap<String, String>>,
    ret_ty: &str,
) -> Option<(Vec<String>, bool)> {
    let mut env = initial_env.clone();
    let mut out: Vec<String> = Vec::new();
    let mut needs_mut_self = false;
    let mut has_guaranteed_return = false;

    // For Python, track indentation stack so we can close `if`/`elif`/`else`/`for`/`while` blocks.
    let is_python = matches!(lang, SourceLanguage::Python);
    let mut indent_stack: Vec<usize> = Vec::new();
    let mut brace_depth: i32 = 0;

    for raw in lines {
        let indent = raw.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let trimmed = raw.trim();

        // Skip standalone braces in C++/JS that are handled explicitly
        if trimmed == "{" {
            continue;
        }
        if trimmed == "}" {
            if !is_python && brace_depth > 0 {
                brace_depth -= 1;
                out.push("}".to_string());
                continue;
            }
            return None;
        }
        if trimmed == "} else {" || trimmed == "else {" {
            if !is_python && brace_depth > 0 {
                out.push("} else {".to_string());
                continue;
            }
            return None;
        }

        // Close Python blocks when dedenting
        if is_python {
            while let Some(&top_indent) = indent_stack.last() {
                if indent <= top_indent
                    && !trimmed.starts_with("elif ")
                    && !trimmed.starts_with("else:")
                {
                    indent_stack.pop();
                    out.push("}".to_string());
                } else {
                    break;
                }
            }
        }

        // Comments
        if trimmed.starts_with('#') || trimmed.starts_with("//") {
            let text = trimmed.trim_start_matches('#').trim_start_matches('/').trim();
            out.push(format!("// {}", text));
            continue;
        }

        // Python `pass`
        if trimmed == "pass" {
            continue;
        }

        // Print / std::cout / console.log
        if let Some(print_stmt) = try_translate_print(trimmed, &env, self_fields) {
            out.push(print_stmt);
            continue;
        }

        // Control flow: if / elif / else
        if let Some(cond_raw) = strip_if_header(trimmed, is_python) {
            let (cond_expr, cond_ty) = translate_expr(cond_raw, &env, self_fields, Some("bool"))?;
            if cond_ty != "bool" {
                return None;
            }
            out.push(format!("if {} {{", cond_expr));
            if is_python {
                indent_stack.push(indent);
            } else {
                brace_depth += 1;
            }
            continue;
        }
        if let Some(cond_raw) = strip_elif_header(trimmed, is_python) {
            let (cond_expr, cond_ty) = translate_expr(cond_raw, &env, self_fields, Some("bool"))?;
            if cond_ty != "bool" {
                return None;
            }
            if is_python {
                if indent_stack.last().copied() == Some(indent) {
                    out.push(format!("}} else if {} {{", cond_expr));
                } else {
                    return None;
                }
            } else if brace_depth > 0 {
                out.push(format!("}} else if {} {{", cond_expr));
            } else {
                return None;
            }
            continue;
        }
        if trimmed == "else:" && is_python {
            if indent_stack.last().copied() == Some(indent) {
                out.push("} else {".to_string());
                continue;
            }
            return None;
        }

        // Loops: Python `for x in range(...)` / `while cond:` / C++/JS `while (cond) {`
        if let Some((var_name, range_expr)) = strip_python_for_range(trimmed, &env, self_fields) {
            env.insert(var_name.clone(), "i64".to_string());
            out.push(format!("for {} in {} {{", var_name, range_expr));
            indent_stack.push(indent);
            continue;
        }
        if let Some(cond_raw) = strip_while_header(trimmed, is_python) {
            let (cond_expr, cond_ty) = translate_expr(cond_raw, &env, self_fields, Some("bool"))?;
            if cond_ty != "bool" {
                return None;
            }
            out.push(format!("while {} {{", cond_expr));
            if is_python {
                indent_stack.push(indent);
            } else {
                brace_depth += 1;
            }
            continue;
        }

        // Return statement
        if let Some(ret_raw) = strip_return(trimmed) {
            if ret_ty == "()" {
                if ret_raw.is_empty() {
                    out.push("return;".to_string());
                    if indent_stack.is_empty() && brace_depth == 0 {
                        has_guaranteed_return = true;
                    }
                    continue;
                }
                return None;
            }
            let (expr, expr_ty) = translate_expr(ret_raw, &env, self_fields, Some(ret_ty))?;
            if expr_ty != ret_ty {
                return None;
            }
            out.push(format!("return {};", expr));
            if indent_stack.is_empty() && brace_depth == 0 {
                has_guaranteed_return = true;
            }
            continue;
        }

        // Self field assignment: `self.x = expr` or `this.x = expr` or `this->x = expr`
        if let Some((field_raw, rhs_raw)) = split_self_assignment(trimmed) {
            let fields = self_fields?;
            let fname = to_snake_case(field_raw);
            let expected_ty = fields.get(&fname)?;
            let (rhs, rhs_ty) = translate_expr(rhs_raw, &env, self_fields, Some(expected_ty))?;
            if &rhs_ty != expected_ty {
                return None;
            }
            out.push(format!("self.{} = {};", fname, rhs));
            needs_mut_self = true;
            continue;
        }

        // Compound assignment: `x += expr` / `x -= expr`
        if let Some((var_raw, op, rhs_raw)) = split_compound_assignment(trimmed) {
            let vname = to_snake_case(var_raw);
            let existing_ty = env.get(&vname)?.clone();
            if !is_numeric_type(&existing_ty) {
                return None;
            }
            let (rhs, rhs_ty) = translate_expr(rhs_raw, &env, self_fields, Some(&existing_ty))?;
            if rhs_ty != existing_ty {
                return None;
            }
            out.push(format!("{} {} {};", vname, op, rhs));
            continue;
        }

        // Variable binding / assignment: `let x = expr;`, `int x = expr;`, `x = expr`
        if let Some((var_raw, declared_ty_hint, rhs_raw)) = split_var_binding(trimmed) {
            let vname = escape_rust_keyword(&to_snake_case(var_raw));
            let expected = declared_ty_hint
                .as_deref()
                .map(|t| map_type(Some(t), None))
                .or_else(|| env.get(&vname).cloned());
            let (rhs, rhs_ty) =
                translate_expr(rhs_raw, &env, self_fields, expected.as_deref())?;
            if let Some(exp) = &expected {
                if exp != &rhs_ty {
                    return None;
                }
            }
            if env.contains_key(&vname) {
                out.push(format!("{} = {};", vname, rhs));
            } else {
                env.insert(vname.clone(), rhs_ty);
                out.push(format!("let mut {} = {};", vname, rhs));
            }
            continue;
        }

        // Unrecognized complex statement -> trigger safe fallback for the whole function body
        return None;
    }

    // Close any remaining Python blocks
    while indent_stack.pop().is_some() {
        out.push("}".to_string());
    }
    if brace_depth != 0 {
        return None;
    }

    // Ensure non-unit functions always return a value on all paths
    if ret_ty != "()" && !has_guaranteed_return {
        out.push(default_value_for_type(ret_ty));
    }

    Some((out, needs_mut_self))
}

fn try_translate_print(
    trimmed: &str,
    env: &BTreeMap<String, String>,
    self_fields: Option<&BTreeMap<String, String>>,
) -> Option<String> {
    let clean = trimmed.trim_end_matches(';').trim();

    // Python `print(...)` or JS `console.log(...)`
    let inner = if let Some(rest) = clean.strip_prefix("print(").and_then(|s| s.strip_suffix(')')) {
        Some(rest.trim())
    } else if let Some(rest) = clean
        .strip_prefix("console.log(")
        .and_then(|s| s.strip_suffix(')'))
    {
        Some(rest.trim())
    } else {
        None
    };

    if let Some(arg) = inner {
        if arg.is_empty() {
            return Some("println!();".to_string());
        }
        if is_quoted_literal(arg) {
            let content = strip_quotes(arg);
            return Some(format!("println!(\"{}\");", escape_str_literal(content)));
        }
        if let Some((expr, _)) = translate_expr(arg, env, self_fields, None) {
            return Some(format!("println!(\"{{:?}}\", {});", expr));
        }
        return None;
    }

    // C++ `std::cout << ...` or `cout << ...`
    if clean.starts_with("std::cout") || clean.starts_with("cout") {
        let rest = clean
            .trim_start_matches("std::cout")
            .trim_start_matches("cout")
            .trim();
        let parts: Vec<&str> = rest
            .split("<<")
            .map(|p| p.trim())
            .filter(|p| !p.is_empty() && *p != "std::endl" && *p != "endl")
            .collect();
        if parts.is_empty() {
            return Some("println!();".to_string());
        }
        if parts.len() == 1 && is_quoted_literal(parts[0]) {
            let content = strip_quotes(parts[0]);
            return Some(format!("println!(\"{}\");", escape_str_literal(content)));
        }
        let mut fmt_str = String::new();
        let mut args = Vec::new();
        for p in parts {
            if is_quoted_literal(p) {
                fmt_str.push_str(&escape_str_literal(strip_quotes(p)).replace('{', "{{").replace('}', "}}"));
            } else {
                let (expr, _) = translate_expr(p, env, self_fields, None)?;
                fmt_str.push_str("{:?}");
                args.push(expr);
            }
        }
        if args.is_empty() {
            return Some(format!("println!(\"{}\");", fmt_str));
        }
        return Some(format!("println!(\"{}\", {});", fmt_str, args.join(", ")));
    }

    None
}

fn strip_if_header(trimmed: &str, is_python: bool) -> Option<&str> {
    if is_python {
        trimmed
            .strip_prefix("if ")
            .and_then(|s| s.strip_suffix(':'))
            .map(|s| s.trim())
    } else {
        let rest = trimmed.strip_prefix("if")?.trim();
        let rest = rest.strip_suffix('{')?.trim();
        rest.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .map(|s| s.trim())
    }
}

fn strip_elif_header(trimmed: &str, is_python: bool) -> Option<&str> {
    if is_python {
        trimmed
            .strip_prefix("elif ")
            .and_then(|s| s.strip_suffix(':'))
            .map(|s| s.trim())
    } else {
        let rest = trimmed
            .strip_prefix("} else if")
            .or_else(|| trimmed.strip_prefix("else if"))?
            .trim();
        let rest = rest.strip_suffix('{')?.trim();
        rest.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .map(|s| s.trim())
    }
}

fn strip_while_header(trimmed: &str, is_python: bool) -> Option<&str> {
    if is_python {
        trimmed
            .strip_prefix("while ")
            .and_then(|s| s.strip_suffix(':'))
            .map(|s| s.trim())
    } else {
        let rest = trimmed.strip_prefix("while")?.trim();
        let rest = rest.strip_suffix('{')?.trim();
        rest.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .map(|s| s.trim())
    }
}

fn strip_python_for_range(
    trimmed: &str,
    env: &BTreeMap<String, String>,
    self_fields: Option<&BTreeMap<String, String>>,
) -> Option<(String, String)> {
    let rest = trimmed.strip_prefix("for ")?.strip_suffix(':')?.trim();
    let (var_raw, iter_raw) = rest.split_once(" in ")?;
    let var_name = escape_rust_keyword(&to_snake_case(var_raw.trim()));
    let range_inner = iter_raw.trim().strip_prefix("range(")?.strip_suffix(')')?;
    let parts: Vec<&str> = range_inner.split(',').map(|s| s.trim()).collect();
    match parts.len() {
        1 => {
            let (end_expr, end_ty) = translate_expr(parts[0], env, self_fields, Some("i64"))?;
            if end_ty != "i64" {
                return None;
            }
            Some((var_name, format!("0..{}", end_expr)))
        }
        2 => {
            let (start_expr, start_ty) = translate_expr(parts[0], env, self_fields, Some("i64"))?;
            let (end_expr, end_ty) = translate_expr(parts[1], env, self_fields, Some("i64"))?;
            if start_ty != "i64" || end_ty != "i64" {
                return None;
            }
            Some((var_name, format!("{}..{}", start_expr, end_expr)))
        }
        _ => None,
    }
}

fn strip_return(trimmed: &str) -> Option<&str> {
    let clean = trimmed.trim_end_matches(';').trim();
    if clean == "return" {
        return Some("");
    }
    clean.strip_prefix("return ").map(|s| s.trim())
}

fn split_self_assignment(trimmed: &str) -> Option<(&str, &str)> {
    let clean = trimmed.trim_end_matches(';').trim();
    let rest = clean
        .strip_prefix("self.")
        .or_else(|| clean.strip_prefix("this."))
        .or_else(|| clean.strip_prefix("this->"))?;
    let (lhs, rhs) = rest.split_once('=')?;
    if rhs.starts_with('=') {
        return None;
    }
    let lhs = lhs.trim();
    if lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !lhs.is_empty() {
        Some((lhs, rhs.trim()))
    } else {
        None
    }
}

fn split_compound_assignment(trimmed: &str) -> Option<(&str, &str, &str)> {
    let clean = trimmed.trim_end_matches(';').trim();
    for op in ["+=", "-=", "*=", "/="] {
        if let Some((lhs, rhs)) = clean.split_once(op) {
            let lhs = lhs.trim();
            if is_simple_ident(lhs) {
                return Some((lhs, op, rhs.trim()));
            }
        }
    }
    None
}

fn split_var_binding(trimmed: &str) -> Option<(&str, Option<String>, &str)> {
    let clean = trimmed.trim_end_matches(';').trim();
    // Avoid `==`, `!=`, `<=`, `>=`
    let eq_idx = find_single_equals(clean)?;
    let lhs = clean[..eq_idx].trim();
    let rhs = clean[eq_idx + 1..].trim();
    if rhs.is_empty() {
        return None;
    }

    // JS/TS: `let x = ...`, `const x = ...`, `var x = ...`, `let x: number = ...`
    for kw in ["let ", "const ", "var ", "auto "] {
        if let Some(rest) = lhs.strip_prefix(kw) {
            let rest = rest.trim();
            if let Some((name, ty)) = rest.split_once(':') {
                let name = name.trim();
                if is_simple_ident(name) {
                    return Some((name, Some(ty.trim().to_string()), rhs));
                }
            } else if is_simple_ident(rest) {
                return Some((rest, None, rhs));
            }
            return None;
        }
    }

    // C++ typed declaration: `int x = ...`, `double y = ...`, `std::string s = ...`, `bool ok = ...`
    let tokens: Vec<&str> = lhs.split_whitespace().collect();
    if tokens.len() == 2 && is_simple_ident(tokens[1]) {
        return Some((tokens[1], Some(tokens[0].to_string()), rhs));
    }

    // Python annotated assignment: `x: int = ...`
    if let Some((name, ty)) = lhs.split_once(':') {
        let name = name.trim();
        if is_simple_ident(name) {
            return Some((name, Some(ty.trim().to_string()), rhs));
        }
    }

    // Plain assignment: `x = ...`
    if is_simple_ident(lhs) {
        return Some((lhs, None, rhs));
    }

    None
}

fn find_single_equals(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut depth = 0i32;
    for i in 0..bytes.len() {
        let c = bytes[i] as char;
        if c == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if in_single || in_double {
            continue;
        }
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => {
                let prev = if i > 0 { bytes[i - 1] as char } else { '\0' };
                let next = if i + 1 < bytes.len() {
                    bytes[i + 1] as char
                } else {
                    '\0'
                };
                if prev != '=' && prev != '!' && prev != '<' && prev != '>' && next != '=' {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Translate a safe expression into `(rust_expr, inferred_rust_type)`.
fn translate_expr(
    raw: &str,
    env: &BTreeMap<String, String>,
    self_fields: Option<&BTreeMap<String, String>>,
    expected_ty: Option<&str>,
) -> Option<(String, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    // Strip redundant outer parentheses
    if s.starts_with('(') && s.ends_with(')') && has_matching_outer_parens(s) {
        let (inner, ty) = translate_expr(&s[1..s.len() - 1], env, self_fields, expected_ty)?;
        return Some((format!("({})", inner), ty));
    }

    // Boolean literals
    if s == "true" || s == "True" {
        return Some(("true".to_string(), "bool".to_string()));
    }
    if s == "false" || s == "False" {
        return Some(("false".to_string(), "bool".to_string()));
    }

    // String literals
    if is_quoted_literal(s) {
        let unquoted = strip_quotes(s);
        return Some((
            format!("String::from(\"{}\")", escape_str_literal(unquoted)),
            "String".to_string(),
        ));
    }

    // Numeric literals
    if let Ok(n) = s.parse::<i64>() {
        if expected_ty == Some("f64") {
            return Some((format!("{:.1}", n as f64), "f64".to_string()));
        }
        if expected_ty == Some("u64") && n >= 0 {
            return Some((format!("{}", n), "u64".to_string()));
        }
        return Some((format!("{}", n), "i64".to_string()));
    }
    if s.contains('.') {
        if let Ok(f) = s.parse::<f64>() {
            if f.is_finite() {
                return Some((format!("{:?}", f), "f64".to_string()));
            }
        }
    }

    // Unary negation / logical not
    if let Some(rest) = s.strip_prefix("not ").or_else(|| s.strip_prefix('!')) {
        let (inner, ty) = translate_expr(rest.trim(), env, self_fields, Some("bool"))?;
        if ty == "bool" {
            return Some((format!("!({})", inner), "bool".to_string()));
        }
        return None;
    }
    if let Some(rest) = s.strip_prefix('-') {
        let (inner, ty) = translate_expr(rest.trim(), env, self_fields, expected_ty)?;
        if is_numeric_type(&ty) && ty != "u64" && ty != "usize" {
            return Some((format!("-({})", inner), ty));
        }
        return None;
    }

    // Logical binary ops (`or` / `||`, `and` / `&&`)
    for (src_op, rust_op) in [(" or ", "||"), ("||", "||"), (" and ", "&&"), ("&&", "&&")] {
        if let Some((l, r)) = split_binary_op(s, src_op) {
            let (le, lt) = translate_expr(l, env, self_fields, Some("bool"))?;
            let (re, rt) = translate_expr(r, env, self_fields, Some("bool"))?;
            if lt == "bool" && rt == "bool" {
                return Some((format!("({} {} {})", le, rust_op, re), "bool".to_string()));
            }
            return None;
        }
    }

    // Comparison binary ops
    for op in ["==", "!=", "<=", ">=", "<", ">"] {
        if let Some((l, r)) = split_binary_op(s, op) {
            let (le, lt) = translate_expr(l, env, self_fields, None)?;
            let (re, rt) = translate_expr(r, env, self_fields, Some(&lt))?;
            if lt == rt {
                return Some((format!("({} {} {})", le, op, re), "bool".to_string()));
            }
            return None;
        }
    }

    // Arithmetic binary ops (`+`, `-`, `*`, `/`, `%`)
    for op in ["+", "-", "*", "/", "%"] {
        if let Some((l, r)) = split_binary_op(s, op) {
            let (le, lt) = translate_expr(l, env, self_fields, expected_ty)?;
            let (re, rt) = translate_expr(r, env, self_fields, Some(&lt))?;
            if op == "+" && lt == "String" && rt == "String" {
                return Some((format!("format!(\"{{}}{{}}\", {}, {})", le, re), "String".to_string()));
            }
            if is_numeric_type(&lt) && is_numeric_type(&rt) {
                if lt == rt {
                    return Some((format!("({} {} {})", le, op, re), lt));
                }
                // Safe int <-> float promotion when one side is f64 and the other is i64/u64
                if (is_float_type(&lt) && is_int_type(&rt))
                    || (is_int_type(&lt) && is_float_type(&rt))
                {
                    let l_cast = if is_int_type(&lt) {
                        format!("({} as f64)", le)
                    } else {
                        le
                    };
                    let r_cast = if is_int_type(&rt) {
                        format!("({} as f64)", re)
                    } else {
                        re
                    };
                    return Some((format!("({} {} {})", l_cast, op, r_cast), "f64".to_string()));
                }
            }
            return None;
        }
    }

    // Self field access: `self.field` / `this.field` / `this->field`
    if let Some(field_raw) = s
        .strip_prefix("self.")
        .or_else(|| s.strip_prefix("this."))
        .or_else(|| s.strip_prefix("this->"))
    {
        if is_simple_ident(field_raw) {
            if let Some(fields) = self_fields {
                let fname = to_snake_case(field_raw);
                if let Some(ty) = fields.get(&fname) {
                    let expr = if ty == "String" || ty.starts_with("Vec<") || ty.starts_with("Option<") || ty.starts_with("std::") {
                        format!("self.{}.clone()", fname)
                    } else {
                        format!("self.{}", fname)
                    };
                    return Some((expr, ty.clone()));
                }
            }
        }
        return None;
    }

    // Local / parameter identifier
    if is_simple_ident(s) {
        let vname = escape_rust_keyword(&to_snake_case(s));
        if let Some(ty) = env.get(&vname) {
            let expr = if ty == "String" || ty.starts_with("Vec<") || ty.starts_with("Option<") || ty.starts_with("std::") {
                format!("{}.clone()", vname)
            } else {
                vname
            };
            return Some((expr, ty.clone()));
        }
        // Also check self_fields directly (C++ implicit `this->field`)
        if let Some(fields) = self_fields {
            let fname = to_snake_case(s);
            if let Some(ty) = fields.get(&fname) {
                let expr = if ty == "String" || ty.starts_with("Vec<") || ty.starts_with("Option<") || ty.starts_with("std::") {
                    format!("self.{}.clone()", fname)
                } else {
                    format!("self.{}", fname)
                };
                return Some((expr, ty.clone()));
            }
        }
    }

    None
}

fn split_binary_op<'a>(s: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let bytes = s.as_bytes();
    let op_bytes = op.as_bytes();
    if bytes.len() <= op_bytes.len() {
        return None;
    }
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    // Scan right-to-left for left-associativity
    let mut i = bytes.len() - op_bytes.len();
    loop {
        let c = bytes[i] as char;
        if c == '\'' && !in_double {
            in_single = !in_single;
        } else if c == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double {
            match c {
                ')' | ']' | '}' => depth += 1,
                '(' | '[' | '{' => depth -= 1,
                _ => {}
            }
            if depth == 0 && i > 0 && &bytes[i..i + op_bytes.len()] == op_bytes {
                // Avoid matching `=` inside `==`, `!=`, `<=`, `>=`, or `-` inside `->`
                let prev = bytes[i - 1] as char;
                let next = if i + op_bytes.len() < bytes.len() {
                    bytes[i + op_bytes.len()] as char
                } else {
                    '\0'
                };
                let is_part_of_longer_op = match op {
                    "<" | ">" => next == '=' || prev == '-' || prev == '<' || next == '<' || prev == '>' || next == '>',
                    "-" => next == '>' || prev == '(' || prev == '+' || prev == '-' || prev == '*' || prev == '/' || prev == '=',
                    _ => false,
                };
                if !is_part_of_longer_op {
                    let left = s[..i].trim();
                    let right = s[i + op_bytes.len()..].trim();
                    if !left.is_empty() && !right.is_empty() {
                        return Some((left, right));
                    }
                }
            }
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    None
}

fn has_matching_outer_parens(s: &str) -> bool {
    let mut depth = 0i32;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i < s.len() - 1 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

fn is_simple_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_quoted_literal(s: &str) -> bool {
    let t = s.trim();
    t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"') && !t[1..t.len() - 1].contains('"'))
            || (t.starts_with('\'') && t.ends_with('\'') && !t[1..t.len() - 1].contains('\'')))
}

fn strip_quotes(s: &str) -> &str {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

pub fn escape_str_literal(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn unique_name(base: &str, seen: &mut HashSet<String>) -> String {
    if seen.insert(base.to_string()) {
        return base.to_string();
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{}_{}", base, idx);
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustifinizer_core::{FieldIR, ParamIR};

    #[test]
    fn test_translate_python_arithmetic_and_if() {
        let f = FunctionIR {
            name: "compute_score".into(),
            params: vec![
                ParamIR {
                    name: "base".into(),
                    source_type: Some("int".into()),
                    default_value: None,
                },
                ParamIR {
                    name: "bonus".into(),
                    source_type: Some("int".into()),
                    default_value: None,
                },
            ],
            return_type: Some("int".into()),
            is_async: false,
            is_public: true,
            body_lines: vec![
                "    total = base + bonus".into(),
                "    if total > 100:".into(),
                "        return 100".into(),
                "    else:".into(),
                "        return total".into(),
            ],
            doc: Some("Compute capped score".into()),
            line_start: 1,
            line_end: 6,
        };
        let ctx = TypeContext::default();
        let (code, _, ret_ty) = translate_function(&f, "compute_score", &SourceLanguage::Python, &ctx, None);
        assert_eq!(ret_ty, "i64");
        assert!(code.contains("let mut total = (base + bonus);"));
        assert!(code.contains("if (total > 100) {"));
        assert!(code.contains("return 100;"));
        assert!(code.contains("return total;"));
    }

    #[test]
    fn test_translate_complex_body_falls_back_safely() {
        let f = FunctionIR {
            name: "fetch_remote".into(),
            params: vec![],
            return_type: Some("str".into()),
            is_async: true,
            is_public: true,
            body_lines: vec!["    return requests.get('https://example.com').json()['title']".into()],
            doc: None,
            line_start: 1,
            line_end: 2,
        };
        let ctx = TypeContext::default();
        let (code, _, _) = translate_function(&f, "fetch_remote", &SourceLanguage::Python, &ctx, None);
        assert!(code.contains("// Original python body preserved"));
        assert!(code.contains("String::new()"));
    }

    #[test]
    fn test_translate_struct_with_method() {
        let s = StructIR {
            name: "Counter".into(),
            fields: vec![FieldIR {
                name: "value".into(),
                source_type: Some("int".into()),
                default_value: Some("0".into()),
            }],
            methods: vec![FunctionIR {
                name: "increment".into(),
                params: vec![
                    ParamIR {
                        name: "self".into(),
                        source_type: None,
                        default_value: None,
                    },
                    ParamIR {
                        name: "delta".into(),
                        source_type: Some("int".into()),
                        default_value: None,
                    },
                ],
                return_type: Some("int".into()),
                is_async: false,
                is_public: true,
                body_lines: vec![
                    "        self.value = self.value + delta".into(),
                    "        return self.value".into(),
                ],
                doc: None,
                line_start: 3,
                line_end: 6,
            }],
            base_types: vec![],
            doc: None,
            line_start: 1,
        };
        let ctx = TypeContext::default();
        let (code, mcount) = translate_struct(&s, "Counter", &SourceLanguage::Python, &ctx);
        assert_eq!(mcount, 1);
        assert!(code.contains("pub struct Counter"));
        assert!(code.contains("pub fn new(value: i64) -> Self"));
        assert!(code.contains("pub fn increment(&mut self, delta: i64) -> i64"));
        assert!(code.contains("self.value = (self.value + delta);"));
    }
}
