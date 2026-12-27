pub mod ir;
pub mod json;
pub mod plan;

pub use ir::*;
pub use json::{JsonValue, ToJson};
pub use plan::*;

use std::fmt;

/// Unified error type for Rustifinizer operations.
#[derive(Debug, Clone)]
pub struct RustifinizerError {
    pub code: &'static str,
    pub message: String,
}

impl RustifinizerError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn io(err: std::io::Error) -> Self {
        Self::new("IO_ERROR", err.to_string())
    }
}

impl fmt::Display for RustifinizerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for RustifinizerError {}

impl From<std::io::Error> for RustifinizerError {
    fn from(value: std::io::Error) -> Self {
        Self::io(value)
    }
}

pub type Result<T> = std::result::Result<T, RustifinizerError>;

/// Convert any file/module/symbol name into a valid Rust snake_case identifier.
pub fn to_snake_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    let mut prev_lower_or_digit = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if prev_lower_or_digit && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
                prev_lower_or_digit = false;
            } else {
                out.push(ch);
                prev_lower_or_digit = true;
            }
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
            prev_lower_or_digit = false;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    let ident = if trimmed.is_empty() {
        "module".to_string()
    } else if trimmed.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        format!("m_{}", trimmed)
    } else {
        trimmed
    };
    escape_rust_keyword(&ident)
}

/// Convert any name into a valid Rust PascalCase identifier.
pub fn to_pascal_case(input: &str) -> String {
    let mut out = String::new();
    let mut capitalize = true;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize {
                out.push(ch.to_ascii_uppercase());
                capitalize = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize = true;
        }
    }
    if out.is_empty() {
        "Item".to_string()
    } else if out.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        format!("T{}", out)
    } else {
        out
    }
}

/// Escape Rust strict/reserved keywords by appending `_item`.
pub fn escape_rust_keyword(ident: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do",
        "final", "macro", "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
    ];
    if KEYWORDS.contains(&ident) {
        format!("{}_item", ident)
    } else {
        ident.to_string()
    }
}
