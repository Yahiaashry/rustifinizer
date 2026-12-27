use rustifinizer_core::{
    to_pascal_case, to_snake_case, ArchitecturePlan, CodebaseIR, Result, RustifinizerError,
    VerificationReport, WorkspaceLayout,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Verify a generated Rust project by running `cargo check` and `cargo test`,
/// and checking 1-to-1 route and symbol parity against the source `CodebaseIR`.
pub fn verify_generated_project(
    ir: &CodebaseIR,
    plan: &ArchitecturePlan,
    generated_dir: &Path,
) -> Result<VerificationReport> {
    if !generated_dir.exists() || !generated_dir.is_dir() {
        return Err(RustifinizerError::new(
            "VERIFICATION_DIR_NOT_FOUND",
            format!(
                "Generated project directory does not exist: {}",
                generated_dir.display()
            ),
        ));
    }

    let check_output = Command::new("cargo")
        .arg("check")
        .current_dir(generated_dir)
        .output()?;

    let cargo_check_passed = check_output.status.success();
    let compiler_stdout = String::from_utf8_lossy(&check_output.stdout).into_owned();
    let compiler_stderr = String::from_utf8_lossy(&check_output.stderr).into_owned();

    let (cargo_test_passed, test_stdout, test_stderr) = if cargo_check_passed {
        let test_output = Command::new("cargo")
            .arg("test")
            .current_dir(generated_dir)
            .output()?;
        (
            test_output.status.success(),
            String::from_utf8_lossy(&test_output.stdout).into_owned(),
            String::from_utf8_lossy(&test_output.stderr).into_owned(),
        )
    } else {
        (false, String::new(), String::new())
    };

    let source_dirs = collect_search_dirs(generated_dir, plan);
    let mut rust_files = Vec::new();
    for dir in &source_dirs {
        collect_rs_files(dir, &mut rust_files)?;
    }

    let mut code_identifiers = HashSet::new();
    let mut string_literals = Vec::new();
    let mut stubs_remaining = 0usize;
    for file_path in &rust_files {
        let contents = fs::read_to_string(file_path)?;
        scan_rust_source(&contents, &mut code_identifiers, &mut string_literals);
        if !is_in_tests_dir(file_path) {
            stubs_remaining += count_stub_markers(&contents);
        }
    }

    let (route_parity_ratio, missing_routes) = compute_route_parity(ir, &string_literals);
    let (symbol_parity_ratio, missing_symbols) = compute_symbol_parity(ir, &code_identifiers);

    Ok(VerificationReport {
        project_dir: generated_dir.display().to_string(),
        cargo_check_passed,
        cargo_test_passed,
        route_parity_ratio,
        symbol_parity_ratio,
        stubs_remaining,
        missing_routes,
        missing_symbols,
        compiler_stdout,
        compiler_stderr,
        test_stdout,
        test_stderr,
    })
}

/// Render a human-readable `VERIFICATION_REPORT.md` summarizing compile checks,
/// test results, route and symbol parity, missing items, and compiler diagnostics.
pub fn render_verification_markdown(report: &VerificationReport) -> String {
    let mut md = String::new();

    let overall_ok = report.cargo_check_passed
        && report.cargo_test_passed
        && report.missing_routes.is_empty()
        && report.missing_symbols.is_empty();

    md.push_str("# Verification Report\n\n");
    md.push_str(&format!("- **Project Directory**: `{}`\n", report.project_dir));
    md.push_str(&format!(
        "- **Overall Status**: {}\n\n",
        if overall_ok { "PASS" } else { "FAIL" }
    ));

    md.push_str("## Summary\n\n");
    md.push_str("| Check | Status |\n");
    md.push_str("| --- | --- |\n");
    md.push_str(&format!(
        "| `cargo check` | {} |\n",
        if report.cargo_check_passed {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    let test_status = if !report.cargo_check_passed {
        "SKIPPED (compile failed)"
    } else if report.cargo_test_passed {
        "PASS"
    } else {
        "FAIL"
    };
    md.push_str(&format!("| `cargo test` | {} |\n", test_status));
    md.push_str(&format!(
        "| Route Parity | {:.1}% ({} missing) |\n",
        report.route_parity_ratio * 100.0,
        report.missing_routes.len()
    ));
    md.push_str(&format!(
        "| Symbol Parity | {:.1}% ({} missing) |\n",
        report.symbol_parity_ratio * 100.0,
        report.missing_symbols.len()
    ));
    md.push_str(&format!(
        "| Stubs Remaining | {} |\n\n",
        report.stubs_remaining
    ));

    md.push_str("## Missing Routes\n\n");
    if report.missing_routes.is_empty() {
        md.push_str("None. All routes are accounted for.\n\n");
    } else {
        for route in &report.missing_routes {
            md.push_str(&format!("- `{}`\n", route));
        }
        md.push('\n');
    }

    md.push_str("## Missing Symbols\n\n");
    if report.missing_symbols.is_empty() {
        md.push_str("None. All structs and functions are accounted for.\n\n");
    } else {
        for sym in &report.missing_symbols {
            md.push_str(&format!("- `{}`\n", sym));
        }
        md.push('\n');
    }

    if !report.compiler_stderr.trim().is_empty() || !report.compiler_stdout.trim().is_empty() {
        md.push_str("## Compiler Diagnostics\n\n");
        if !report.compiler_stderr.trim().is_empty() {
            md.push_str("### stderr\n\n```text\n");
            md.push_str(report.compiler_stderr.trim_end());
            md.push_str("\n```\n\n");
        }
        if !report.compiler_stdout.trim().is_empty() {
            md.push_str("### stdout\n\n```text\n");
            md.push_str(report.compiler_stdout.trim_end());
            md.push_str("\n```\n\n");
        }
    }

    if !report.test_stdout.trim().is_empty() || !report.test_stderr.trim().is_empty() {
        md.push_str("## Test Output\n\n");
        if !report.test_stdout.trim().is_empty() {
            md.push_str("### stdout\n\n```text\n");
            md.push_str(report.test_stdout.trim_end());
            md.push_str("\n```\n\n");
        }
        if !report.test_stderr.trim().is_empty() {
            md.push_str("### stderr\n\n```text\n");
            md.push_str(report.test_stderr.trim_end());
            md.push_str("\n```\n\n");
        }
    }

    md
}

fn collect_search_dirs(generated_dir: &Path, plan: &ArchitecturePlan) -> Vec<PathBuf> {
    let mut dirs = vec![generated_dir.join("src"), generated_dir.join("tests")];
    if let WorkspaceLayout::MultiCrateWorkspace { crates } = &plan.layout {
        for crate_name in crates {
            let crate_dir = generated_dir.join("crates").join(crate_name);
            dirs.push(crate_dir.join("src"));
            dirs.push(crate_dir.join("tests"));
        }
    }
    dirs
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() || !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn is_in_tests_dir(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str() == "tests")
}

/// Count unimplemented scaffold stubs (`body preserved for manual/LLM refinement`,
/// `todo!(`, or `unimplemented!(`) so an LLM agent can track remaining porting work.
fn count_stub_markers(source: &str) -> usize {
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.contains("body preserved for manual/LLM refinement")
                || trimmed.contains("todo!(")
                || trimmed.contains("unimplemented!(")
        })
        .count()
}

fn compute_route_parity(ir: &CodebaseIR, string_literals: &[String]) -> (f64, Vec<String>) {
    if ir.routes.is_empty() {
        return (1.0, Vec::new());
    }

    let mut matched = 0usize;
    let mut missing = Vec::new();

    for route in &ir.routes {
        let variants = route_path_variants(&route.path);
        let found = variants
            .iter()
            .any(|variant| route_variant_matches(variant, string_literals));

        if found {
            matched += 1;
        } else if route.method.trim().is_empty() {
            missing.push(route.path.clone());
        } else {
            missing.push(format!("{} {}", route.method, route.path));
        }
    }

    let ratio = matched as f64 / ir.routes.len() as f64;
    (ratio, missing)
}

fn route_variant_matches(variant: &str, string_literals: &[String]) -> bool {
    let trimmed_variant = variant.trim_end_matches('/');
    string_literals.iter().any(|lit| {
        if lit == variant {
            return true;
        }
        if variant == "/" {
            return lit.ends_with(" /");
        }
        let trimmed_lit = lit.trim_end_matches('/');
        trimmed_lit == trimmed_variant || lit.ends_with(&format!(" {}", variant))
    })
}

/// Produce canonical route path variants so framework parameter conversions
/// (e.g., Flask `<int:id>` -> Axum `:id` or `{id}`) still satisfy route parity.
fn route_path_variants(path: &str) -> Vec<String> {
    let mut variants = vec![path.to_string()];

    if path.contains('<') && path.contains('>') {
        let colon = convert_angle_params(path, ":", "");
        let brace = convert_angle_params(path, "{", "}");
        if !variants.contains(&colon) {
            variants.push(colon);
        }
        if !variants.contains(&brace) {
            variants.push(brace);
        }
    } else if path.contains(':') {
        let brace = convert_colon_params_to_braces(path);
        if !variants.contains(&brace) {
            variants.push(brace);
        }
    } else if path.contains('{') && path.contains('}') {
        let colon = convert_brace_params_to_colon(path);
        if !variants.contains(&colon) {
            variants.push(colon);
        }
    }

    variants
}

fn convert_angle_params(path: &str, prefix: &str, suffix: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut inner = String::new();
            for c in chars.by_ref() {
                if c == '>' {
                    break;
                }
                inner.push(c);
            }
            let param_name = inner.rsplit(':').next().unwrap_or(&inner).trim();
            out.push_str(prefix);
            out.push_str(param_name);
            out.push_str(suffix);
        } else {
            out.push(ch);
        }
    }
    out
}

fn convert_colon_params_to_braces(path: &str) -> String {
    path.split('/')
        .map(|seg| {
            if let Some(name) = seg.strip_prefix(':') {
                format!("{{{}}}", name)
            } else {
                seg.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn convert_brace_params_to_colon(path: &str) -> String {
    path.split('/')
        .map(|seg| {
            if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                format!(":{}", inner)
            } else {
                seg.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn compute_symbol_parity(
    ir: &CodebaseIR,
    code_identifiers: &HashSet<String>,
) -> (f64, Vec<String>) {
    let mut total = 0usize;
    let mut matched = 0usize;
    let mut missing = Vec::new();

    for module in &ir.modules {
        for st in &module.structs {
            total += 1;
            let expected = to_pascal_case(&st.name);
            if code_identifiers.contains(&expected) {
                matched += 1;
            } else {
                missing.push(format!("struct {} ({})", expected, module.module_name));
            }
        }
        for func in &module.functions {
            total += 1;
            let expected = to_snake_case(&func.name);
            if code_identifiers.contains(&expected) {
                matched += 1;
            } else {
                missing.push(format!("fn {} ({})", expected, module.module_name));
            }
        }
    }

    if total == 0 {
        return (1.0, missing);
    }

    let ratio = matched as f64 / total as f64;
    (ratio, missing)
}

/// Lightweight Rust lexical scanner that extracts code identifiers (outside comments
/// and string literals) and string literal contents (outside comments).
fn scan_rust_source(
    source: &str,
    identifiers: &mut HashSet<String>,
    string_literals: &mut Vec<String>,
) {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // Line comment: // ...
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Block comment: /* ... */ (supports nesting)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }

        // Raw string literal: r"..." or r#"..."# (or br"...")
        if (b == b'r' || (b == b'b' && i + 1 < len && bytes[i + 1] == b'r'))
            && i + 1 < len
        {
            let start_r = if b == b'b' { i + 1 } else { i };
            let mut j = start_r + 1;
            let mut hashes = 0usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                j += 1;
                let content_start = j;
                while j < len {
                    if bytes[j] == b'"' {
                        let mut k = j + 1;
                        let mut matched_hashes = 0usize;
                        while k < len && matched_hashes < hashes && bytes[k] == b'#' {
                            matched_hashes += 1;
                            k += 1;
                        }
                        if matched_hashes == hashes {
                            string_literals.push(source[content_start..j].to_string());
                            j = k;
                            break;
                        }
                    }
                    j += 1;
                }
                i = j;
                continue;
            }
        }

        // Standard string literal: "..."
        if b == b'"' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                let c = bytes[i];
                if c == b'\\' && i + 1 < len {
                    let next = bytes[i + 1];
                    match next {
                        b'"' => lit.push('"'),
                        b'\\' => lit.push('\\'),
                        b'n' => lit.push('\n'),
                        b'r' => lit.push('\r'),
                        b't' => lit.push('\t'),
                        _ => {
                            lit.push('\\');
                            lit.push(next as char);
                        }
                    }
                    i += 2;
                } else if c == b'"' {
                    i += 1;
                    break;
                } else {
                    // Advance by full UTF-8 char
                    let ch = source[i..].chars().next().unwrap();
                    lit.push(ch);
                    i += ch.len_utf8();
                }
            }
            string_literals.push(lit);
            continue;
        }

        // Character literal: 'a', '\n', '\'' (avoid confusing with lifetimes like 'a)
        if b == b'\'' {
            if i + 2 < len && bytes[i + 1] == b'\\' {
                // Escaped char literal like '\n' or '\''
                if let Some(end_offset) = source[i + 2..].find('\'') {
                    if end_offset <= 6 {
                        i = i + 2 + end_offset + 1;
                        continue;
                    }
                }
            } else if i + 2 < len && bytes[i + 2] == b'\'' {
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }

        // Identifier token
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            identifiers.insert(source[start..i].to_string());
            continue;
        }

        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustifinizer_core::{
        FunctionIR, ModuleIR, ProjectKind, ResponseKind, RouteIR, SourceLanguage, StructIR,
    };
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn create_temp_crate_dir(prefix: &str) -> PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "rustifinizer_verifier_test_{}_{}_{}",
            prefix,
            std::process::id(),
            id
        ));
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(dir.join("src")).expect("create temp src dir");
        dir
    }

    fn sample_plan() -> ArchitecturePlan {
        ArchitecturePlan {
            rust_project_name: "mini_app".to_string(),
            layout: WorkspaceLayout::SingleLibraryAndBinary,
            async_runtime: false,
            has_web_server: true,
            web_framework: "standalone".to_string(),
            error_strategy: "Result".to_string(),
            concurrency_strategy: "std::thread".to_string(),
            architecture_rationale: vec![],
            crate_mappings: vec![],
            module_mappings: vec![],
            preserved_assets: vec![],
            route_count: 2,
            symbol_count: 3,
        }
    }

    fn sample_ir(routes: Vec<RouteIR>, structs: Vec<StructIR>, functions: Vec<FunctionIR>) -> CodebaseIR {
        CodebaseIR {
            project_name: "mini_app".to_string(),
            root_path: "/tmp/mini_app".to_string(),
            primary_language: SourceLanguage::Python,
            project_kind: ProjectKind::WebService,
            detected_frameworks: vec!["flask".to_string()],
            language_breakdown: BTreeMap::new(),
            modules: vec![ModuleIR {
                relative_path: "app.py".to_string(),
                module_name: "app".to_string(),
                language: SourceLanguage::Python,
                line_count: 42,
                imports: vec![],
                structs,
                functions,
                constants: vec![],
                routes: routes.clone(),
                is_entrypoint: true,
                raw_source: String::new(),
            }],
            assets: vec![],
            dependencies: vec![],
            routes,
            total_files: 1,
            total_lines: 42,
        }
    }

    fn make_struct(name: &str) -> StructIR {
        StructIR {
            name: name.to_string(),
            fields: vec![],
            methods: vec![],
            base_types: vec![],
            doc: None,
            line_start: 1,
        }
    }

    fn make_fn(name: &str) -> FunctionIR {
        FunctionIR {
            name: name.to_string(),
            params: vec![],
            return_type: None,
            is_async: false,
            is_public: true,
            body_lines: vec![],
            doc: None,
            line_start: 1,
            line_end: 5,
        }
    }

    fn make_route(method: &str, path: &str, handler: &str) -> RouteIR {
        RouteIR {
            method: method.to_string(),
            path: path.to_string(),
            handler_name: handler.to_string(),
            source_file: "app.py".to_string(),
            response_kind: ResponseKind::Json,
            template_or_asset: None,
            body_lines: vec![],
        }
    }

    fn write_mini_crate(dir: &Path, lib_rs: &str, test_rs: Option<&str>) {
        let cargo_toml = r#"[package]
name = "mini_app"
version = "0.1.0"
edition = "2021"
"#;
        fs::write(dir.join("Cargo.toml"), cargo_toml).expect("write Cargo.toml");
        fs::write(dir.join("src").join("lib.rs"), lib_rs).expect("write src/lib.rs");
        if let Some(tests) = test_rs {
            fs::create_dir_all(dir.join("tests")).expect("create tests dir");
            fs::write(dir.join("tests").join("integration.rs"), tests).expect("write tests");
        }
    }

    #[test]
    fn test_verify_passing_project_with_full_parity() {
        let dir = create_temp_crate_dir("passing");
        let lib_rs = r#"
pub struct UserAccount {
    pub id: u64,
}

pub fn get_health() -> &'static str {
    "ok"
}

pub fn fetch_user(id: u64) -> UserAccount {
    UserAccount { id }
}

pub fn route_table() -> Vec<(&'static str, &'static str)> {
    vec![
        ("GET", "/health"),
        ("GET", "/users/:id"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_works() {
        assert_eq!(get_health(), "ok");
        assert_eq!(fetch_user(7).id, 7);
        assert_eq!(route_table().len(), 2);
    }
}
"#;
        write_mini_crate(&dir, lib_rs, None);

        let ir = sample_ir(
            vec![
                make_route("GET", "/health", "get_health"),
                make_route("GET", "/users/<int:id>", "fetch_user"),
            ],
            vec![make_struct("user_account")],
            vec![make_fn("getHealth"), make_fn("fetch_user")],
        );
        let plan = sample_plan();

        let report = verify_generated_project(&ir, &plan, &dir).expect("verification succeeds");
        let _ = fs::remove_dir_all(&dir);

        assert!(report.cargo_check_passed, "stderr: {}", report.compiler_stderr);
        assert!(report.cargo_test_passed, "stderr: {}", report.test_stderr);
        assert!((report.route_parity_ratio - 1.0).abs() < f64::EPSILON);
        assert!((report.symbol_parity_ratio - 1.0).abs() < f64::EPSILON);
        assert!(report.missing_routes.is_empty());
        assert!(report.missing_symbols.is_empty());

        let md = render_verification_markdown(&report);
        assert!(md.contains("**Overall Status**: PASS"));
        assert!(md.contains("| `cargo check` | PASS |"));
        assert!(md.contains("| `cargo test` | PASS |"));
        assert!(md.contains("100.0%"));
    }

    #[test]
    fn test_verify_detects_missing_routes_and_symbols() {
        let dir = create_temp_crate_dir("missing_parity");
        let lib_rs = r#"
// Comment mentioning /missing-route and missing_fn should NOT count!
pub struct PresentModel;

pub fn present_func() -> i32 {
    42
}

pub fn routes() -> &'static [&'static str] {
    &["/present"]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanity() {
        let _ = PresentModel;
        assert_eq!(present_func(), 42);
        assert_eq!(routes()[0], "/present");
    }
}
"#;
        write_mini_crate(&dir, lib_rs, None);

        let ir = sample_ir(
            vec![
                make_route("GET", "/present", "present_func"),
                make_route("POST", "/missing-route", "missing_fn"),
            ],
            vec![make_struct("present_model"), make_struct("MissingStruct")],
            vec![make_fn("presentFunc"), make_fn("missing_fn")],
        );
        let plan = sample_plan();

        let report = verify_generated_project(&ir, &plan, &dir).expect("verification runs");
        let _ = fs::remove_dir_all(&dir);

        assert!(report.cargo_check_passed);
        assert!(report.cargo_test_passed);
        assert!((report.route_parity_ratio - 0.5).abs() < f64::EPSILON);
        assert!((report.symbol_parity_ratio - 0.5).abs() < f64::EPSILON);
        assert_eq!(report.missing_routes, vec!["POST /missing-route".to_string()]);
        assert_eq!(
            report.missing_symbols,
            vec![
                "struct MissingStruct (app)".to_string(),
                "fn missing_fn (app)".to_string()
            ]
        );

        let md = render_verification_markdown(&report);
        assert!(md.contains("**Overall Status**: FAIL"));
        assert!(md.contains("50.0%"));
        assert!(md.contains("POST /missing-route"));
        assert!(md.contains("struct MissingStruct (app)"));
        assert!(md.contains("fn missing_fn (app)"));
    }

    #[test]
    fn test_verify_handles_compile_failure_and_empty_ir() {
        let dir = create_temp_crate_dir("compile_fail");
        let lib_rs = r#"
pub fn broken() -> i32 {
    "not_an_integer"
}
"#;
        write_mini_crate(&dir, lib_rs, None);

        let ir = sample_ir(vec![], vec![], vec![]);
        let plan = sample_plan();

        let report = verify_generated_project(&ir, &plan, &dir).expect("verification runs");
        let _ = fs::remove_dir_all(&dir);

        assert!(!report.cargo_check_passed);
        assert!(!report.cargo_test_passed);
        assert!(report.test_stdout.is_empty());
        assert!(!report.compiler_stderr.is_empty());
        assert!((report.route_parity_ratio - 1.0).abs() < f64::EPSILON);
        assert!((report.symbol_parity_ratio - 1.0).abs() < f64::EPSILON);

        let md = render_verification_markdown(&report);
        assert!(md.contains("| `cargo check` | FAIL |"));
        assert!(md.contains("SKIPPED (compile failed)"));
        assert!(md.contains("## Compiler Diagnostics"));
    }

    #[test]
    fn test_verify_scans_tests_directory_and_nonexistent_dir_error() {
        let missing_dir = std::env::temp_dir().join("rustifinizer_verifier_does_not_exist_99999");
        let ir = sample_ir(vec![], vec![], vec![]);
        let plan = sample_plan();
        assert!(verify_generated_project(&ir, &plan, &missing_dir).is_err());

        let dir = create_temp_crate_dir("tests_dir");
        let lib_rs = r#"
pub fn core_helper() -> bool {
    true
}
"#;
        let test_rs = r#"
#[test]
fn checks_route_in_integration_test() {
    let route = "/from-tests";
    assert_eq!(route, "/from-tests");
    assert!(mini_app::core_helper());
}
"#;
        write_mini_crate(&dir, lib_rs, Some(test_rs));

        let ir_with_route = sample_ir(
            vec![make_route("GET", "/from-tests", "core_helper")],
            vec![],
            vec![make_fn("core_helper")],
        );

        let report = verify_generated_project(&ir_with_route, &plan, &dir).expect("runs");
        let _ = fs::remove_dir_all(&dir);

        assert!(report.cargo_check_passed);
        assert!(report.cargo_test_passed);
        assert!((report.route_parity_ratio - 1.0).abs() < f64::EPSILON);
        assert!((report.symbol_parity_ratio - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_verify_handles_test_failure_and_root_route_precision() {
        let dir = create_temp_crate_dir("test_fail");
        let lib_rs = r##"
// A comment with slashes / and /* nested / block */ should not satisfy "/" route
pub fn raw_route() -> &'static str {
    r#"/api/raw"#
}

#[cfg(test)]
mod tests {
    #[test]
    fn intentional_failure() {
        assert_eq!(1, 2);
    }
}
"##;
        write_mini_crate(&dir, lib_rs, None);

        let ir = sample_ir(
            vec![
                make_route("GET", "/", "index"),
                make_route("GET", "/api/raw", "raw_route"),
            ],
            vec![],
            vec![make_fn("raw_route")],
        );
        let plan = sample_plan();

        let report = verify_generated_project(&ir, &plan, &dir).expect("runs");
        let _ = fs::remove_dir_all(&dir);

        assert!(report.cargo_check_passed);
        assert!(!report.cargo_test_passed);
        assert!((report.route_parity_ratio - 0.5).abs() < f64::EPSILON);
        assert_eq!(report.missing_routes, vec!["GET /".to_string()]);
        assert!((report.symbol_parity_ratio - 1.0).abs() < f64::EPSILON);

        let md = render_verification_markdown(&report);
        assert!(md.contains("**Overall Status**: FAIL"));
        assert!(md.contains("| `cargo check` | PASS |"));
        assert!(md.contains("| `cargo test` | FAIL |"));
        assert!(md.contains("## Test Output"));
    }

    #[test]
    fn test_verify_counts_remaining_stubs() {
        let dir = create_temp_crate_dir("stubs_count");
        let lib_rs = r#"
pub fn pending_one() -> String {
    // Original python body preserved for manual/LLM refinement:
    // return "hello"
    String::new()
}

pub fn pending_two() -> i64 {
    todo!("port from source")
}
"#;
        write_mini_crate(&dir, lib_rs, None);

        let ir = sample_ir(
            vec![],
            vec![],
            vec![make_fn("pending_one"), make_fn("pending_two")],
        );
        let plan = sample_plan();

        let report = verify_generated_project(&ir, &plan, &dir).expect("runs");
        let _ = fs::remove_dir_all(&dir);

        assert!(report.cargo_check_passed);
        assert!(report.cargo_test_passed);
        assert_eq!(report.stubs_remaining, 2);

        let md = render_verification_markdown(&report);
        assert!(md.contains("| Stubs Remaining | 2 |"));
    }
}
