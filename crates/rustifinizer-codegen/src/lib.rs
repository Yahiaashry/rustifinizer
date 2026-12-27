use rustifinizer_core::{ArchitecturePlan, CodebaseIR, CodegenConfig, GenerationReport, Result};
use std::path::Path;

pub fn generate_rust_project(
    _ir: &CodebaseIR,
    _plan: &ArchitecturePlan,
    _output_dir: &Path,
    _config: &CodegenConfig,
) -> Result<GenerationReport> {
    unimplemented!("Implemented by codegen worker")
}
