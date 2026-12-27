use rustifinizer_core::{ArchitecturePlan, CodebaseIR, Result, VerificationReport};
use std::path::Path;

pub fn verify_generated_project(
    _ir: &CodebaseIR,
    _plan: &ArchitecturePlan,
    _generated_dir: &Path,
) -> Result<VerificationReport> {
    unimplemented!("Implemented by verifier worker")
}
