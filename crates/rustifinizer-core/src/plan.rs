use crate::json::{JsonValue, ToJson};
use std::collections::BTreeMap;

/// Target runtime mode for generated Rust code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRuntime {
    /// Idiomatic Rust ecosystem crates (`axum`, `tokio`, `serde`, `clap`, `thiserror`, `tracing`).
    Idiomatic,
    /// Zero-dependency Rust stdlib implementation that compiles and runs offline immediately.
    Standalone,
}

impl TargetRuntime {
    pub fn as_str(&self) -> &'static str {
        match self {
            TargetRuntime::Idiomatic => "idiomatic",
            TargetRuntime::Standalone => "standalone",
        }
    }
}

/// Recommended Rust crate mapping for a source dependency or capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateMapping {
    pub source_dependency: String,
    pub rust_crate: String,
    pub version: String,
    pub features: Vec<String>,
    pub rationale: String,
}

/// 1-to-1 mapping from a source module to a target Rust file/module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleMapping {
    pub source_path: String,
    pub target_rust_path: String,
    pub rust_module_name: String,
    pub target_crate: String,
    pub symbols_mapped: Vec<String>,
    pub routes_mapped: Vec<String>,
    pub notes: Vec<String>,
}

/// Architecture style chosen for the Rust port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceLayout {
    SingleBinaryCrate,
    SingleLibraryAndBinary,
    MultiCrateWorkspace { crates: Vec<String> },
}

impl WorkspaceLayout {
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkspaceLayout::SingleBinaryCrate => "single_binary_crate",
            WorkspaceLayout::SingleLibraryAndBinary => "single_library_and_binary",
            WorkspaceLayout::MultiCrateWorkspace { .. } => "multi_crate_workspace",
        }
    }
}

/// Complete architectural blueprint produced by `rustifinizer-architect`.
#[derive(Debug, Clone)]
pub struct ArchitecturePlan {
    pub rust_project_name: String,
    pub layout: WorkspaceLayout,
    pub async_runtime: bool,
    pub has_web_server: bool,
    pub web_framework: String,
    pub error_strategy: String,
    pub concurrency_strategy: String,
    pub architecture_rationale: Vec<String>,
    pub crate_mappings: Vec<CrateMapping>,
    pub module_mappings: Vec<ModuleMapping>,
    pub preserved_assets: Vec<String>,
    pub route_count: usize,
    pub symbol_count: usize,
}

/// Configuration for code generation.
#[derive(Debug, Clone)]
pub struct CodegenConfig {
    pub target_runtime: TargetRuntime,
    pub copy_static_assets: bool,
    pub generate_tests: bool,
    pub generate_migration_map: bool,
    pub llm_endpoint: Option<String>,
    pub llm_model: Option<String>,
}

impl Default for CodegenConfig {
    fn default() -> Self {
        Self {
            target_runtime: TargetRuntime::Idiomatic,
            copy_static_assets: true,
            generate_tests: true,
            generate_migration_map: true,
            llm_endpoint: None,
            llm_model: None,
        }
    }
}

/// Output summary from code generation.
#[derive(Debug, Clone)]
pub struct GenerationReport {
    pub output_dir: String,
    pub generated_files: Vec<String>,
    pub copied_assets: Vec<String>,
    pub routes_generated: usize,
    pub structs_generated: usize,
    pub functions_generated: usize,
    pub warnings: Vec<String>,
}

/// Result of verifying a generated Rust project.
#[derive(Debug, Clone)]
pub struct VerificationReport {
    pub project_dir: String,
    pub cargo_check_passed: bool,
    pub cargo_test_passed: bool,
    pub route_parity_ratio: f64,
    pub symbol_parity_ratio: f64,
    pub stubs_remaining: usize,
    pub missing_routes: Vec<String>,
    pub missing_symbols: Vec<String>,
    pub compiler_stdout: String,
    pub compiler_stderr: String,
    pub test_stdout: String,
    pub test_stderr: String,
}

impl ToJson for CrateMapping {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("source_dependency".into(), JsonValue::Str(self.source_dependency.clone()));
        map.insert("rust_crate".into(), JsonValue::Str(self.rust_crate.clone()));
        map.insert("version".into(), JsonValue::Str(self.version.clone()));
        map.insert(
            "features".into(),
            JsonValue::Array(self.features.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert("rationale".into(), JsonValue::Str(self.rationale.clone()));
        JsonValue::Object(map)
    }
}

impl ToJson for ModuleMapping {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("source_path".into(), JsonValue::Str(self.source_path.clone()));
        map.insert("target_rust_path".into(), JsonValue::Str(self.target_rust_path.clone()));
        map.insert("rust_module_name".into(), JsonValue::Str(self.rust_module_name.clone()));
        map.insert("target_crate".into(), JsonValue::Str(self.target_crate.clone()));
        map.insert(
            "symbols_mapped".into(),
            JsonValue::Array(self.symbols_mapped.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "routes_mapped".into(),
            JsonValue::Array(self.routes_mapped.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "notes".into(),
            JsonValue::Array(self.notes.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        JsonValue::Object(map)
    }
}

impl ToJson for ArchitecturePlan {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("rust_project_name".into(), JsonValue::Str(self.rust_project_name.clone()));
        map.insert("layout".into(), JsonValue::Str(self.layout.as_str().into()));
        map.insert("async_runtime".into(), JsonValue::Bool(self.async_runtime));
        map.insert("has_web_server".into(), JsonValue::Bool(self.has_web_server));
        map.insert("web_framework".into(), JsonValue::Str(self.web_framework.clone()));
        map.insert("error_strategy".into(), JsonValue::Str(self.error_strategy.clone()));
        map.insert("concurrency_strategy".into(), JsonValue::Str(self.concurrency_strategy.clone()));
        map.insert(
            "architecture_rationale".into(),
            JsonValue::Array(self.architecture_rationale.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "crate_mappings".into(),
            JsonValue::Array(self.crate_mappings.iter().map(|c| c.to_json()).collect()),
        );
        map.insert(
            "module_mappings".into(),
            JsonValue::Array(self.module_mappings.iter().map(|m| m.to_json()).collect()),
        );
        map.insert(
            "preserved_assets".into(),
            JsonValue::Array(self.preserved_assets.iter().map(|a| JsonValue::Str(a.clone())).collect()),
        );
        map.insert("route_count".into(), JsonValue::Num(self.route_count as f64));
        map.insert("symbol_count".into(), JsonValue::Num(self.symbol_count as f64));
        JsonValue::Object(map)
    }
}

impl ToJson for GenerationReport {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("output_dir".into(), JsonValue::Str(self.output_dir.clone()));
        map.insert(
            "generated_files".into(),
            JsonValue::Array(self.generated_files.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "copied_assets".into(),
            JsonValue::Array(self.copied_assets.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert("routes_generated".into(), JsonValue::Num(self.routes_generated as f64));
        map.insert("structs_generated".into(), JsonValue::Num(self.structs_generated as f64));
        map.insert("functions_generated".into(), JsonValue::Num(self.functions_generated as f64));
        map.insert(
            "warnings".into(),
            JsonValue::Array(self.warnings.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        JsonValue::Object(map)
    }
}

impl ToJson for VerificationReport {
    fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("project_dir".into(), JsonValue::Str(self.project_dir.clone()));
        map.insert("cargo_check_passed".into(), JsonValue::Bool(self.cargo_check_passed));
        map.insert("cargo_test_passed".into(), JsonValue::Bool(self.cargo_test_passed));
        map.insert("route_parity_ratio".into(), JsonValue::Num(self.route_parity_ratio));
        map.insert("symbol_parity_ratio".into(), JsonValue::Num(self.symbol_parity_ratio));
        map.insert("stubs_remaining".into(), JsonValue::Num(self.stubs_remaining as f64));
        map.insert(
            "missing_routes".into(),
            JsonValue::Array(self.missing_routes.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert(
            "missing_symbols".into(),
            JsonValue::Array(self.missing_symbols.iter().map(|s| JsonValue::Str(s.clone())).collect()),
        );
        map.insert("compiler_stderr".into(), JsonValue::Str(self.compiler_stderr.clone()));
        map.insert("test_stdout".into(), JsonValue::Str(self.test_stdout.clone()));
        JsonValue::Object(map)
    }
}
