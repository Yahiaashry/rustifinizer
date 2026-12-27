use crate::json::{JsonValue, ToJson};
use std::collections::BTreeMap;

/// Supported source programming languages detected in a codebase.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceLanguage {
    Python,
    Cpp,
    C,
    TypeScript,
    JavaScript,
    Html,
    Css,
    Sql,
    Go,
    Rust,
    Unknown(String),
}

impl SourceLanguage {
    pub fn as_str(&self) -> &str {
        match self {
            SourceLanguage::Python => "python",
            SourceLanguage::Cpp => "cpp",
            SourceLanguage::C => "c",
            SourceLanguage::TypeScript => "typescript",
            SourceLanguage::JavaScript => "javascript",
            SourceLanguage::Html => "html",
            SourceLanguage::Css => "css",
            SourceLanguage::Sql => "sql",
            SourceLanguage::Go => "go",
            SourceLanguage::Rust => "rust",
            SourceLanguage::Unknown(s) => s.as_str(),
        }
    }

    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "py" | "pyw" => SourceLanguage::Python,
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => SourceLanguage::Cpp,
            "c" | "h" => SourceLanguage::C,
            "ts" | "tsx" => SourceLanguage::TypeScript,
            "js" | "jsx" | "mjs" | "cjs" => SourceLanguage::JavaScript,
            "html" | "htm" | "jinja" | "jinja2" | "j2" | "ejs" => SourceLanguage::Html,
            "css" | "scss" | "sass" => SourceLanguage::Css,
            "sql" => SourceLanguage::Sql,
            "go" => SourceLanguage::Go,
            "rs" => SourceLanguage::Rust,
            other => SourceLanguage::Unknown(other.to_string()),
        }
    }
}

/// Detected application / framework kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectKind {
    WebService,
    FullstackWebsite,
    CliApplication,
    Library,
    SystemsEngine,
    Hybrid,
}

impl ProjectKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProjectKind::WebService => "web_service",
            ProjectKind::FullstackWebsite => "fullstack_website",
            ProjectKind::CliApplication => "cli_application",
            ProjectKind::Library => "library",
            ProjectKind::SystemsEngine => "systems_engine",
            ProjectKind::Hybrid => "hybrid",
        }
    }
}

/// Parameter of a function or method in the source codebase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamIR {
    pub name: String,
    pub source_type: Option<String>,
    pub default_value: Option<String>,
}

/// Function or method extracted from source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionIR {
    pub name: String,
    pub params: Vec<ParamIR>,
    pub return_type: Option<String>,
    pub is_async: bool,
    pub is_public: bool,
    pub body_lines: Vec<String>,
    pub doc: Option<String>,
    pub line_start: usize,
    pub line_end: usize,
}

/// Field of a class / struct / data model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldIR {
    pub name: String,
    pub source_type: Option<String>,
    pub default_value: Option<String>,
}

/// Class / struct / interface extracted from source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructIR {
    pub name: String,
    pub fields: Vec<FieldIR>,
    pub methods: Vec<FunctionIR>,
    pub base_types: Vec<String>,
    pub doc: Option<String>,
    pub line_start: usize,
}

/// HTTP route / endpoint extracted from web frameworks (Flask, FastAPI, Express, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteIR {
    pub method: String,
    pub path: String,
    pub handler_name: String,
    pub source_file: String,
    pub response_kind: ResponseKind,
    pub template_or_asset: Option<String>,
    pub body_lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseKind {
    Json,
    Html,
    Text,
    StaticFile,
    Redirect,
}

impl ResponseKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResponseKind::Json => "json",
            ResponseKind::Html => "html",
            ResponseKind::Text => "text",
            ResponseKind::StaticFile => "static_file",
            ResponseKind::Redirect => "redirect",
        }
    }
}

/// Constant / global variable extracted from source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantIR {
    pub name: String,
    pub source_type: Option<String>,
    pub value: String,
}

/// Static asset or template file (HTML, CSS, JS, images, etc.) that must be preserved 1-to-1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFileIR {
    pub relative_path: String,
    pub kind: String,
    pub size_bytes: u64,
}

/// Analyzed source module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleIR {
    pub relative_path: String,
    pub module_name: String,
    pub language: SourceLanguage,
    pub line_count: usize,
    pub imports: Vec<String>,
    pub structs: Vec<StructIR>,
    pub functions: Vec<FunctionIR>,
    pub constants: Vec<ConstantIR>,
    pub routes: Vec<RouteIR>,
    pub is_entrypoint: bool,
    pub raw_source: String,
}

/// External dependency discovered in manifests (requirements.txt, package.json, CMakeLists.txt, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyIR {
    pub name: String,
    pub version: Option<String>,
    pub ecosystem: String,
    pub source_manifest: String,
}

/// Complete language-agnostic Intermediate Representation of a codebase.
#[derive(Debug, Clone)]
pub struct CodebaseIR {
    pub project_name: String,
    pub root_path: String,
    pub primary_language: SourceLanguage,
    pub project_kind: ProjectKind,
    pub detected_frameworks: Vec<String>,
    pub language_breakdown: BTreeMap<String, usize>,
    pub modules: Vec<ModuleIR>,
    pub assets: Vec<AssetFileIR>,
    pub dependencies: Vec<DependencyIR>,
    pub routes: Vec<RouteIR>,
    pub total_files: usize,
    pub total_lines: usize,
}

impl ToJson for RouteIR {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("method".into(), JsonValue::Str(self.method.clone()));
        map.insert("path".into(), JsonValue::Str(self.path.clone()));
        map.insert("handler_name".into(), JsonValue::Str(self.handler_name.clone()));
        map.insert("source_file".into(), JsonValue::Str(self.source_file.clone()));
        map.insert("response_kind".into(), JsonValue::Str(self.response_kind.as_str().into()));
        if let Some(t) = &self.template_or_asset {
            map.insert("template_or_asset".into(), JsonValue::Str(t.clone()));
        }
        JsonValue::Object(map)
    }
}

impl ToJson for ModuleIR {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("relative_path".into(), JsonValue::Str(self.relative_path.clone()));
        map.insert("module_name".into(), JsonValue::Str(self.module_name.clone()));
        map.insert("language".into(), JsonValue::Str(self.language.as_str().into()));
        map.insert("line_count".into(), JsonValue::Num(self.line_count as f64));
        map.insert("is_entrypoint".into(), JsonValue::Bool(self.is_entrypoint));
        map.insert(
            "imports".into(),
            JsonValue::Array(self.imports.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "structs".into(),
            JsonValue::Array(self.structs.iter().map(|s| JsonValue::Str(s.name.clone())).collect()),
        );
        map.insert(
            "functions".into(),
            JsonValue::Array(self.functions.iter().map(|f| JsonValue::Str(f.name.clone())).collect()),
        );
        map.insert(
            "routes".into(),
            JsonValue::Array(self.routes.iter().map(|r| r.to_json()).collect()),
        );
        JsonValue::Object(map)
    }
}

impl ToJson for CodebaseIR {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("project_name".into(), JsonValue::Str(self.project_name.clone()));
        map.insert("root_path".into(), JsonValue::Str(self.root_path.clone()));
        map.insert("primary_language".into(), JsonValue::Str(self.primary_language.as_str().into()));
        map.insert("project_kind".into(), JsonValue::Str(self.project_kind.as_str().into()));
        map.insert(
            "detected_frameworks".into(),
            JsonValue::Array(self.detected_frameworks.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        let mut lang_map = BTreeMap::new();
        for (k, v) in &self.language_breakdown {
            lang_map.insert(k.clone(), JsonValue::Num(*v as f64));
        }
        map.insert("language_breakdown".into(), JsonValue::Object(lang_map));
        map.insert("total_files".into(), JsonValue::Num(self.total_files as f64));
        map.insert("total_lines".into(), JsonValue::Num(self.total_lines as f64));
        map.insert(
            "modules".into(),
            JsonValue::Array(self.modules.iter().map(|m| m.to_json()).collect()),
        );
        map.insert(
            "routes".into(),
            JsonValue::Array(self.routes.iter().map(|r| r.to_json()).collect()),
        );
        map.insert(
            "assets".into(),
            JsonValue::Array(self.assets.iter().map(|a| JsonValue::Str(a.relative_path.clone())).collect()),
        );
        map.insert(
            "dependencies".into(),
            JsonValue::Array(self.dependencies.iter().map(|d| JsonValue::Str(d.name.clone())).collect()),
        );
        JsonValue::Object(map)
    }
}
