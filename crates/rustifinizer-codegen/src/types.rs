use rustifinizer_core::to_pascal_case;
use std::collections::{BTreeMap, HashSet};

/// Context of known generated structs across the project so custom types can be
/// resolved to valid in-scope Rust paths (or safely fallen back to `String`).
#[derive(Debug, Clone, Default)]
pub struct TypeContext {
    /// Map of PascalCase struct name -> Rust module name where it is defined.
    pub struct_modules: BTreeMap<String, String>,
    /// Current module name being generated.
    pub current_module: String,
}

impl TypeContext {
    pub fn new(current_module: impl Into<String>, struct_modules: BTreeMap<String, String>) -> Self {
        Self {
            struct_modules,
            current_module: current_module.into(),
        }
    }

    pub fn resolve_custom_type(&self, raw_name: &str) -> String {
        let pascal = to_pascal_case(raw_name);
        if let Some(owner_mod) = self.struct_modules.get(&pascal) {
            if owner_mod == &self.current_module {
                pascal
            } else {
                format!("crate::{}::{}", owner_mod, pascal)
            }
        } else {
            // Unknown external/framework type: fall back to String so generated code always compiles.
            "String".to_string()
        }
    }
}

/// Map a Python, C/C++, or JS/TS type annotation into an idiomatic Rust type.
/// If `ctx` is `Some`, unknown custom types not defined in the generated codebase
/// fall back to `String` to guarantee compilation. If `ctx` is `None`, custom
/// identifiers are mapped to PascalCase struct names directly.
pub fn map_type(raw: Option<&str>, ctx: Option<&TypeContext>) -> String {
    let Some(s) = raw else {
        return "String".to_string();
    };
    let trimmed = clean_type_string(s);
    if trimmed.is_empty() {
        return "String".to_string();
    }
    map_type_inner(&trimmed, ctx)
}

/// Map a return type annotation, defaulting to `()` when absent or void/None.
pub fn map_return_type(raw: Option<&str>, ctx: Option<&TypeContext>) -> String {
    let Some(s) = raw else {
        return "()".to_string();
    };
    let trimmed = clean_type_string(s);
    if trimmed.is_empty() {
        return "()".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "none" | "void" | "undefined" | "null" | "()" | "never"
    ) {
        return "()".to_string();
    }
    map_type_inner(&trimmed, ctx)
}

fn clean_type_string(s: &str) -> String {
    let mut t = s.trim().to_string();
    // Strip C++ qualifiers & references/pointers
    for prefix in &["const ", "volatile ", "struct ", "class ", "typename "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim().to_string();
        }
    }
    // Handle `const char*` / `char *` before stripping `*`
    let normalized_spaces: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = normalized_spaces.to_ascii_lowercase();
    if lower == "const char*" || lower == "const char *" || lower == "char*" || lower == "char *" {
        return "String".to_string();
    }
    t = t.trim_end_matches(&['&', '*', ' '][..]).trim().to_string();
    if let Some(rest) = t.strip_prefix("const ") {
        t = rest.trim().to_string();
    }
    t
}

fn map_type_inner(raw: &str, ctx: Option<&TypeContext>) -> String {
    let s = clean_type_string(raw);
    if s.is_empty() {
        return "String".to_string();
    }

    // Handle trailing `?` (TypeScript/Swift/Kotlin style optional)
    if let Some(inner) = s.strip_suffix('?') {
        let mapped = map_type_inner(inner.trim(), ctx);
        return format!("Option<{}>", mapped);
    }

    // Handle trailing `[]` (JS/TS array syntax, e.g. `number[]`)
    if let Some(inner) = s.strip_suffix("[]") {
        let mapped = map_type_inner(inner.trim(), ctx);
        return format!("Vec<{}>", mapped);
    }

    // Handle union with None / null / undefined (Python 3.10+ `T | None`, TS `T | null | undefined`)
    if let Some(parts) = split_top_level(&s, '|') {
        if parts.len() > 1 {
            let mut is_optional = false;
            let mut non_null = Vec::new();
            for p in parts {
                let pl = p.trim().to_ascii_lowercase();
                if matches!(pl.as_str(), "none" | "null" | "undefined" | "void") {
                    is_optional = true;
                } else if !pl.is_empty() {
                    non_null.push(p.trim());
                }
            }
            if non_null.is_empty() {
                return "()".to_string();
            }
            let base = map_type_inner(non_null[0], ctx);
            if is_optional {
                return format!("Option<{}>", base);
            }
            return base;
        }
    }

    // Handle generic containers with `[...]` (Python) or `<...>` (C++ / TS)
    if let Some((outer, inner)) = split_generic(&s) {
        let outer_lower = strip_namespace(outer).to_ascii_lowercase();
        match outer_lower.as_str() {
            "list" | "vector" | "array" | "sequence" | "iterable" | "set" | "frozenset"
            | "deque" | "vec" | "readonlyarray" => {
                let elem = map_type_inner(inner, ctx);
                return format!("Vec<{}>", elem);
            }
            "optional" | "option" | "maybe" => {
                let elem = map_type_inner(inner, ctx);
                return format!("Option<{}>", elem);
            }
            "dict" | "map" | "unordered_map" | "hashmap" | "btreemap" | "record" | "mapping" => {
                if let Some(args) = split_top_level(inner, ',') {
                    if args.len() >= 2 {
                        let k = map_type_inner(args[0].trim(), ctx);
                        let v = map_type_inner(args[1].trim(), ctx);
                        // HashMap keys in Rust must implement Eq + Hash; f64 does not.
                        let safe_k = if k == "f64" || k == "f32" {
                            "String".to_string()
                        } else {
                            k
                        };
                        return format!("std::collections::HashMap<{}, {}>", safe_k, v);
                    }
                }
                return "std::collections::HashMap<String, String>".to_string();
            }
            "promise" | "awaitable" | "coroutine" | "future" => {
                return map_type_inner(inner, ctx);
            }
            "unique_ptr" | "shared_ptr" | "box" => {
                return map_type_inner(inner, ctx);
            }
            "tuple" => {
                if let Some(args) = split_top_level(inner, ',') {
                    if args.len() == 1 {
                        return map_type_inner(args[0].trim(), ctx);
                    }
                    let mapped: Vec<String> = args
                        .iter()
                        .map(|a| map_type_inner(a.trim(), ctx))
                        .collect();
                    return format!("({})", mapped.join(", "));
                }
            }
            _ => {}
        }
    }

    // Strip C++/Python namespaces like `std::`, `typing.`
    let base = strip_namespace(&s);
    let lower = base.to_ascii_lowercase();

    match lower.as_str() {
        // Strings
        "str" | "string" | "string_view" | "wstring" | "text" | "char" => "String".to_string(),
        // Bytes
        "bytes" | "bytearray" | "uint8array" | "buffer" => "Vec<u8>".to_string(),
        // Signed integers
        "int" | "i64" | "i32" | "i16" | "i8" | "long" | "long long" | "short" | "int64_t"
        | "int32_t" | "int16_t" | "int8_t" | "ssize_t" | "integer" | "bigint" | "signed" => {
            "i64".to_string()
        }
        // Unsigned integers
        "uint" | "u64" | "u32" | "u16" | "u8" | "unsigned" | "unsigned int" | "unsigned long"
        | "uint64_t" | "uint32_t" | "uint16_t" | "uint8_t" | "size_t" | "usize" => {
            "u64".to_string()
        }
        // Floats
        "float" | "double" | "f64" | "f32" | "number" | "decimal" | "long double" => {
            "f64".to_string()
        }
        // Booleans
        "bool" | "boolean" => "bool".to_string(),
        // Unit / Void
        "none" | "void" | "undefined" | "null" | "()" => "()".to_string(),
        // Unparameterized containers
        "list" | "array" | "vector" | "set" => "Vec<String>".to_string(),
        "dict" | "map" | "unordered_map" | "object" | "record" => {
            "std::collections::HashMap<String, String>".to_string()
        }
        // Dynamic / any
        "any" | "unknown" | "auto" | "json" | "value" => "String".to_string(),
        // Custom struct / class
        _ => {
            if let Some(type_ctx) = ctx {
                type_ctx.resolve_custom_type(base)
            } else {
                to_pascal_case(base)
            }
        }
    }
}

/// Infer a Rust type from a literal default value when no type annotation is present.
pub fn infer_type_from_literal(val: &str) -> String {
    let t = val.trim();
    if t.is_empty() {
        return "String".to_string();
    }
    if t == "true" || t == "false" || t == "True" || t == "False" {
        return "bool".to_string();
    }
    if t.parse::<i64>().is_ok() {
        return "i64".to_string();
    }
    if t.contains('.') && t.parse::<f64>().is_ok() {
        return "f64".to_string();
    }
    if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')) {
        return "String".to_string();
    }
    if t.starts_with('[') && t.ends_with(']') {
        return "Vec<String>".to_string();
    }
    if t.starts_with('{') && t.ends_with('}') {
        return "std::collections::HashMap<String, String>".to_string();
    }
    "String".to_string()
}

/// Return a guaranteed-valid Rust default expression for any mapped Rust type.
pub fn default_value_for_type(rust_ty: &str) -> String {
    let t = rust_ty.trim();
    match t {
        "()" => "()".to_string(),
        "String" => "String::new()".to_string(),
        "i64" | "i32" | "i16" | "i8" | "isize" | "u64" | "u32" | "u16" | "u8" | "usize" => {
            "0".to_string()
        }
        "f64" | "f32" => "0.0".to_string(),
        "bool" => "false".to_string(),
        _ if t.starts_with("Vec<") => "Vec::new()".to_string(),
        _ if t.starts_with("Option<") => "None".to_string(),
        _ if t.starts_with("std::collections::HashMap<") || t.starts_with("HashMap<") => {
            "std::collections::HashMap::new()".to_string()
        }
        _ if t.starts_with('(') && t.ends_with(')') => {
            let inner = &t[1..t.len() - 1];
            if let Some(parts) = split_top_level(inner, ',') {
                let defaults: Vec<String> = parts
                    .iter()
                    .map(|p| default_value_for_type(p.trim()))
                    .collect();
                format!("({})", defaults.join(", "))
            } else {
                "Default::default()".to_string()
            }
        }
        _ => "Default::default()".to_string(),
    }
}

/// Collect all known primitive Rust types.
pub fn is_numeric_type(rust_ty: &str) -> bool {
    matches!(
        rust_ty.trim(),
        "i64" | "i32" | "u64" | "u32" | "usize" | "isize" | "f64" | "f32"
    )
}

pub fn is_float_type(rust_ty: &str) -> bool {
    matches!(rust_ty.trim(), "f64" | "f32")
}

pub fn is_int_type(rust_ty: &str) -> bool {
    matches!(rust_ty.trim(), "i64" | "i32" | "u64" | "u32" | "usize" | "isize")
}

fn strip_namespace(s: &str) -> &str {
    let s = s.trim();
    if let Some(pos) = s.rfind("::") {
        &s[pos + 2..]
    } else if let Some(pos) = s.rfind('.') {
        &s[pos + 1..]
    } else {
        s
    }
}

fn split_generic(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim();
    for (open, close) in [('[', ']'), ('<', '>')] {
        if trimmed.ends_with(close) {
            if let Some(idx) = trimmed.find(open) {
                // Ensure matching depth
                let mut depth = 0i32;
                let mut matched_at_end = false;
                for (i, ch) in trimmed.char_indices().skip(idx) {
                    if ch == open {
                        depth += 1;
                    } else if ch == close {
                        depth -= 1;
                        if depth == 0 {
                            matched_at_end = i == trimmed.len() - 1;
                            break;
                        }
                    }
                }
                if matched_at_end && idx > 0 {
                    let outer = trimmed[..idx].trim();
                    let inner = trimmed[idx + 1..trimmed.len() - 1].trim();
                    return Some((outer, inner));
                }
            }
        }
    }
    None
}

fn split_top_level(s: &str, delim: char) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth = (depth - 1).max(0),
            c if c == delim && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    if parts.len() > 1 {
        Some(parts)
    } else {
        None
    }
}

/// Helper to build a `HashSet` of primitive type names if needed by callers.
pub fn primitive_type_names() -> HashSet<&'static str> {
    [
        "String", "i64", "u64", "f64", "bool", "()", "usize", "isize", "i32", "u32", "f32",
    ]
    .into_iter()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_python_types() {
        assert_eq!(map_type(Some("str"), None), "String");
        assert_eq!(map_type(Some("int"), None), "i64");
        assert_eq!(map_type(Some("float"), None), "f64");
        assert_eq!(map_type(Some("bool"), None), "bool");
        assert_eq!(map_type(Some("list[int]"), None), "Vec<i64>");
        assert_eq!(map_type(Some("Optional[str]"), None), "Option<String>");
        assert_eq!(map_type(Some("str | None"), None), "Option<String>");
        assert_eq!(
            map_type(Some("dict[str, float]"), None),
            "std::collections::HashMap<String, f64>"
        );
        assert_eq!(map_type(Some("user_profile"), None), "UserProfile");
    }

    #[test]
    fn test_cpp_types() {
        assert_eq!(map_type(Some("const std::string&"), None), "String");
        assert_eq!(map_type(Some("const char*"), None), "String");
        assert_eq!(map_type(Some("std::vector<double>"), None), "Vec<f64>");
        assert_eq!(
            map_type(Some("std::unordered_map<std::string, int>"), None),
            "std::collections::HashMap<String, i64>"
        );
        assert_eq!(map_type(Some("std::optional<int64_t>"), None), "Option<i64>");
        assert_eq!(map_type(Some("size_t"), None), "u64");
        assert_eq!(map_return_type(Some("void"), None), "()");
    }

    #[test]
    fn test_ts_types() {
        assert_eq!(map_type(Some("number"), None), "f64");
        assert_eq!(map_type(Some("boolean"), None), "bool");
        assert_eq!(map_type(Some("string[]"), None), "Vec<String>");
        assert_eq!(map_type(Some("Array<number>"), None), "Vec<f64>");
        assert_eq!(map_type(Some("string | null"), None), "Option<String>");
        assert_eq!(
            map_type(Some("Record<string, boolean>"), None),
            "std::collections::HashMap<String, bool>"
        );
        assert_eq!(map_type(Some("Promise<string>"), None), "String");
    }

    #[test]
    fn test_type_context_resolution() {
        let mut map = BTreeMap::new();
        map.insert("User".to_string(), "models".to_string());
        let ctx = TypeContext::new("service", map);
        assert_eq!(map_type(Some("User"), Some(&ctx)), "crate::models::User");
        assert_eq!(map_type(Some("UnknownExternal"), Some(&ctx)), "String");
    }
}
