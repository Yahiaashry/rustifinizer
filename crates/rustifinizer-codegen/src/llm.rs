use rustifinizer_core::{Result, RustifinizerError, SourceLanguage};

/// Request payload for optional LLM-assisted refinement of a generated Rust function or module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefinementRequest {
    pub source_language: SourceLanguage,
    pub symbol_name: String,
    pub source_code: String,
    pub draft_rust_code: String,
    pub expected_signature: String,
    pub context_notes: Vec<String>,
}

/// Response produced by a `RefinementBackend`.
#[derive(Debug, Clone, PartialEq)]
pub struct RefinementResponse {
    pub refined_rust_code: String,
    pub modified: bool,
    pub notes: Vec<String>,
}

/// Pluggable backend interface for optional LLM-assisted body refinement.
pub trait RefinementBackend: Send + Sync {
    fn name(&self) -> &str;
    fn refine(&self, request: &RefinementRequest) -> Result<RefinementResponse>;
}

/// Default zero-dependency backend that returns the deterministic draft unchanged.
#[derive(Debug, Default, Clone)]
pub struct NoopRefinementBackend;

impl RefinementBackend for NoopRefinementBackend {
    fn name(&self) -> &str {
        "noop"
    }

    fn refine(&self, request: &RefinementRequest) -> Result<RefinementResponse> {
        Ok(RefinementResponse {
            refined_rust_code: request.draft_rust_code.clone(),
            modified: false,
            notes: vec!["Deterministic translation preserved (no LLM backend configured).".into()],
        })
    }
}

/// External hook stub for future HTTP/CLI LLM refinement endpoints.
/// Keeps `rustifinizer-codegen` zero-dependency while exposing a clean integration point.
#[derive(Debug, Clone)]
pub struct ExternalHookRefinementBackend {
    pub endpoint: String,
    pub model: String,
}

impl ExternalHookRefinementBackend {
    pub fn new(endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
        }
    }
}

impl RefinementBackend for ExternalHookRefinementBackend {
    fn name(&self) -> &str {
        "external_hook"
    }

    fn refine(&self, request: &RefinementRequest) -> Result<RefinementResponse> {
        if self.endpoint.trim().is_empty() {
            return Err(RustifinizerError::new(
                "LLM_CONFIG_ERROR",
                "ExternalHookRefinementBackend requires a non-empty endpoint URL.",
            ));
        }
        // Offline-safe stub: preserves the deterministic draft and records hook metadata.
        Ok(RefinementResponse {
            refined_rust_code: request.draft_rust_code.clone(),
            modified: false,
            notes: vec![format!(
                "External refinement hook configured for endpoint '{}' (model '{}'); deterministic draft kept.",
                self.endpoint, self.model
            )],
        })
    }
}

/// Select the appropriate refinement backend based on optional endpoint/model settings.
pub fn select_backend(
    endpoint: Option<&str>,
    model: Option<&str>,
) -> Box<dyn RefinementBackend> {
    match endpoint {
        Some(ep) if !ep.trim().is_empty() => Box::new(ExternalHookRefinementBackend::new(
            ep.trim(),
            model.unwrap_or("default").trim(),
        )),
        _ => Box::new(NoopRefinementBackend),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_noop_backend_preserves_draft() {
        let backend = NoopRefinementBackend;
        let req = RefinementRequest {
            source_language: SourceLanguage::Python,
            symbol_name: "compute".into(),
            source_code: "return a + b".into(),
            draft_rust_code: "a + b".into(),
            expected_signature: "pub fn compute(a: i64, b: i64) -> i64".into(),
            context_notes: vec![],
        };
        let resp = backend.refine(&req).unwrap();
        assert_eq!(resp.refined_rust_code, "a + b");
        assert!(!resp.modified);
    }

    #[test]
    fn test_external_hook_rejects_empty_endpoint() {
        let backend = ExternalHookRefinementBackend::new("", "gpt-4o");
        let req = RefinementRequest {
            source_language: SourceLanguage::Cpp,
            symbol_name: "run".into(),
            source_code: "".into(),
            draft_rust_code: "()".into(),
            expected_signature: "pub fn run()".into(),
            context_notes: vec![],
        };
        assert!(backend.refine(&req).is_err());
    }
}
