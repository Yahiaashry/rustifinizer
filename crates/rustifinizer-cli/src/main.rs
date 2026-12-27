use rustifinizer_analyzer::analyze_codebase;
use rustifinizer_architect::{plan_architecture, render_architecture_markdown};
use rustifinizer_codegen::generate_rust_project;
use rustifinizer_core::{
    CodebaseIR, CodegenConfig, GenerationReport, RustifinizerError, TargetRuntime, ToJson,
    VerificationReport,
};
use rustifinizer_verifier::verify_generated_project;
use rustifinizer_web::serve_dashboard;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help {
        topic: Option<String>,
    },
    Version,
    Analyze {
        path: PathBuf,
        json: bool,
    },
    Plan {
        path: PathBuf,
        out: Option<PathBuf>,
        json: bool,
    },
    Convert {
        source_path: PathBuf,
        output_path: PathBuf,
        runtime: TargetRuntime,
        verify: bool,
        copy_assets: bool,
        generate_tests: bool,
        llm_endpoint: Option<String>,
        llm_model: Option<String>,
    },
    Verify {
        source_path: PathBuf,
        generated_rust_path: PathBuf,
        json: bool,
        strict: bool,
    },
    Serve {
        port: u16,
    },
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(cmd) => match run_command(cmd) {
            Ok(passed) => {
                if passed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(err) => {
                eprintln!("error: {}", err);
                ExitCode::from(1)
            }
        },
        Err(msg) => {
            eprintln!("error: {}\n", msg);
            eprintln!("{}", usage_summary());
            ExitCode::from(2)
        }
    }
}

fn parse_args(args: &[String]) -> std::result::Result<Command, String> {
    if args.is_empty() {
        return Ok(Command::Help { topic: None });
    }

    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            let topic = args.get(1).cloned();
            Ok(Command::Help { topic })
        }
        "-V" | "--version" | "version" => Ok(Command::Version),
        "analyze" => parse_analyze(&args[1..]),
        "plan" => parse_plan(&args[1..]),
        "convert" => parse_convert(&args[1..]),
        "verify" => parse_verify(&args[1..]),
        "serve" => parse_serve(&args[1..]),
        other => Err(format!("unknown subcommand '{}'", other)),
    }
}

fn parse_analyze(args: &[String]) -> std::result::Result<Command, String> {
    let mut path: Option<PathBuf> = None;
    let mut json = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(Command::Help {
                    topic: Some("analyze".into()),
                })
            }
            "--json" => json = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{}' for 'analyze'", flag))
            }
            val => {
                if path.is_some() {
                    return Err(format!("unexpected positional argument '{}'", val));
                }
                path = Some(PathBuf::from(val));
            }
        }
    }

    let path = path.ok_or_else(|| "missing required <path> argument for 'analyze'".to_string())?;
    Ok(Command::Analyze { path, json })
}

fn parse_plan(args: &[String]) -> std::result::Result<Command, String> {
    let mut path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return Ok(Command::Help {
                    topic: Some("plan".into()),
                })
            }
            "--json" => json = true,
            "--out" | "-o" => {
                let val = next_value(args, &mut i, "--out")?;
                out = Some(PathBuf::from(val));
            }
            flag if flag.starts_with("--out=") => {
                let val = &flag["--out=".len()..];
                if val.is_empty() {
                    return Err("flag '--out' requires a file path".into());
                }
                out = Some(PathBuf::from(val));
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{}' for 'plan'", flag))
            }
            val => {
                if path.is_some() {
                    return Err(format!("unexpected positional argument '{}'", val));
                }
                path = Some(PathBuf::from(val));
            }
        }
        i += 1;
    }

    let path = path.ok_or_else(|| "missing required <path> argument for 'plan'".to_string())?;
    Ok(Command::Plan { path, out, json })
}

fn parse_convert(args: &[String]) -> std::result::Result<Command, String> {
    let mut source_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut runtime = TargetRuntime::Idiomatic;
    let mut verify = false;
    let mut copy_assets = true;
    let mut generate_tests = true;
    let mut llm_endpoint: Option<String> = None;
    let mut llm_model: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return Ok(Command::Help {
                    topic: Some("convert".into()),
                })
            }
            "-o" | "--output" => {
                let val = next_value(args, &mut i, "-o")?;
                output_path = Some(PathBuf::from(val));
            }
            flag if flag.starts_with("--output=") => {
                let val = &flag["--output=".len()..];
                if val.is_empty() {
                    return Err("flag '--output' requires a path".into());
                }
                output_path = Some(PathBuf::from(val));
            }
            "--runtime" => {
                let val = next_value(args, &mut i, "--runtime")?;
                runtime = parse_runtime(&val)?;
            }
            flag if flag.starts_with("--runtime=") => {
                let val = &flag["--runtime=".len()..];
                runtime = parse_runtime(val)?;
            }
            "--verify" => verify = true,
            "--no-assets" => copy_assets = false,
            "--no-tests" => generate_tests = false,
            "--llm-endpoint" => {
                let val = next_value(args, &mut i, "--llm-endpoint")?;
                llm_endpoint = Some(val);
            }
            flag if flag.starts_with("--llm-endpoint=") => {
                let val = &flag["--llm-endpoint=".len()..];
                if val.is_empty() {
                    return Err("flag '--llm-endpoint' requires a URL".into());
                }
                llm_endpoint = Some(val.to_string());
            }
            "--llm-model" => {
                let val = next_value(args, &mut i, "--llm-model")?;
                llm_model = Some(val);
            }
            flag if flag.starts_with("--llm-model=") => {
                let val = &flag["--llm-model=".len()..];
                if val.is_empty() {
                    return Err("flag '--llm-model' requires a model name".into());
                }
                llm_model = Some(val.to_string());
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{}' for 'convert'", flag))
            }
            val => {
                if source_path.is_some() {
                    return Err(format!("unexpected positional argument '{}'", val));
                }
                source_path = Some(PathBuf::from(val));
            }
        }
        i += 1;
    }

    let source_path = source_path
        .ok_or_else(|| "missing required <source_path> argument for 'convert'".to_string())?;
    let output_path = output_path
        .ok_or_else(|| "missing required '-o <output_path>' option for 'convert'".to_string())?;

    Ok(Command::Convert {
        source_path,
        output_path,
        runtime,
        verify,
        copy_assets,
        generate_tests,
        llm_endpoint,
        llm_model,
    })
}

fn parse_verify(args: &[String]) -> std::result::Result<Command, String> {
    let mut source_path: Option<PathBuf> = None;
    let mut generated_rust_path: Option<PathBuf> = None;
    let mut json = false;
    let mut strict = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(Command::Help {
                    topic: Some("verify".into()),
                })
            }
            "--json" => json = true,
            "--strict" => strict = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{}' for 'verify'", flag))
            }
            val => {
                if source_path.is_none() {
                    source_path = Some(PathBuf::from(val));
                } else if generated_rust_path.is_none() {
                    generated_rust_path = Some(PathBuf::from(val));
                } else {
                    return Err(format!("unexpected positional argument '{}'", val));
                }
            }
        }
    }

    let source_path = source_path
        .ok_or_else(|| "missing required <source_path> argument for 'verify'".to_string())?;
    let generated_rust_path = generated_rust_path.ok_or_else(|| {
        "missing required <generated_rust_path> argument for 'verify'".to_string()
    })?;

    Ok(Command::Verify {
        source_path,
        generated_rust_path,
        json,
        strict,
    })
}

fn parse_serve(args: &[String]) -> std::result::Result<Command, String> {
    let mut port: u16 = 3737;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return Ok(Command::Help {
                    topic: Some("serve".into()),
                })
            }
            "--port" | "-p" => {
                let val = next_value(args, &mut i, "--port")?;
                port = parse_port(&val)?;
            }
            flag if flag.starts_with("--port=") => {
                let val = &flag["--port=".len()..];
                port = parse_port(val)?;
            }
            other => {
                return Err(format!("unexpected argument '{}' for 'serve'", other));
            }
        }
        i += 1;
    }

    Ok(Command::Serve { port })
}

fn next_value(
    args: &[String],
    index: &mut usize,
    flag: &str,
) -> std::result::Result<String, String> {
    if *index + 1 >= args.len() {
        return Err(format!("flag '{}' requires a value", flag));
    }
    *index += 1;
    Ok(args[*index].clone())
}

fn parse_runtime(val: &str) -> std::result::Result<TargetRuntime, String> {
    match val.to_ascii_lowercase().as_str() {
        "idiomatic" => Ok(TargetRuntime::Idiomatic),
        "standalone" => Ok(TargetRuntime::Standalone),
        _ => Err(format!(
            "invalid runtime '{}': expected 'idiomatic' or 'standalone'",
            val
        )),
    }
}

fn parse_port(val: &str) -> std::result::Result<u16, String> {
    val.parse::<u16>()
        .ok()
        .filter(|&p| p > 0)
        .ok_or_else(|| format!("invalid port '{}': expected integer in 1..=65535", val))
}

fn run_command(cmd: Command) -> rustifinizer_core::Result<bool> {
    match cmd {
        Command::Help { topic } => {
            println!("{}", help_text(topic.as_deref()));
            Ok(true)
        }
        Command::Version => {
            println!("rustifinizer {}", VERSION);
            Ok(true)
        }
        Command::Analyze { path, json } => {
            ensure_exists(&path)?;
            let ir = analyze_codebase(&path)?;
            if json {
                println!("{}", ir.to_json().to_pretty_string());
            } else {
                print!("{}", format_analyze_summary(&ir));
            }
            Ok(true)
        }
        Command::Plan { path, out, json } => {
            ensure_exists(&path)?;
            let ir = analyze_codebase(&path)?;
            let plan = plan_architecture(&ir);
            let rendered = if json {
                plan.to_json().to_pretty_string()
            } else {
                render_architecture_markdown(&ir, &plan)
            };

            if let Some(out_path) = out {
                if let Some(parent) = out_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                fs::write(&out_path, &rendered)?;
                println!(
                    "Wrote architecture plan for '{}' to {}",
                    plan.rust_project_name,
                    out_path.display()
                );
            } else {
                println!("{}", rendered);
            }
            Ok(true)
        }
        Command::Convert {
            source_path,
            output_path,
            runtime,
            verify,
            copy_assets,
            generate_tests,
            llm_endpoint,
            llm_model,
        } => {
            ensure_exists(&source_path)?;
            let ir = analyze_codebase(&source_path)?;
            let plan = plan_architecture(&ir);
            let config = CodegenConfig {
                target_runtime: runtime,
                copy_static_assets: copy_assets,
                generate_tests,
                generate_migration_map: true,
                llm_endpoint,
                llm_model,
            };

            let gen_report = generate_rust_project(&ir, &plan, &output_path, &config)?;
            print!(
                "{}",
                format_generation_summary(&ir, &plan.rust_project_name, runtime, &gen_report)
            );

            if verify {
                let ver_report = verify_generated_project(&ir, &plan, &output_path)?;
                print!("\n{}", format_verification_report(&ver_report, false));
                return Ok(verification_passed(&ver_report, false));
            }

            Ok(true)
        }
        Command::Verify {
            source_path,
            generated_rust_path,
            json,
            strict,
        } => {
            ensure_exists(&source_path)?;
            ensure_exists(&generated_rust_path)?;
            let ir = analyze_codebase(&source_path)?;
            let plan = plan_architecture(&ir);
            let report = verify_generated_project(&ir, &plan, &generated_rust_path)?;
            if json {
                println!("{}", report.to_json().to_pretty_string());
            } else {
                print!("{}", format_verification_report(&report, strict));
            }
            Ok(verification_passed(&report, strict))
        }
        Command::Serve { port } => {
            println!("Starting Rustifinizer Web Dashboard on http://127.0.0.1:{}", port);
            serve_dashboard(port)?;
            Ok(true)
        }
    }
}

fn ensure_exists(path: &Path) -> rustifinizer_core::Result<()> {
    if !path.exists() {
        return Err(RustifinizerError::new(
            "PATH_NOT_FOUND",
            format!("path does not exist: {}", path.display()),
        ));
    }
    Ok(())
}

fn verification_passed(report: &VerificationReport, strict: bool) -> bool {
    let base = report.cargo_check_passed
        && report.cargo_test_passed
        && report.missing_routes.is_empty()
        && report.missing_symbols.is_empty();
    if strict {
        base && report.stubs_remaining == 0
    } else {
        base
    }
}

fn format_analyze_summary(ir: &CodebaseIR) -> String {
    let mut out = String::new();
    out.push_str("=== Rustifinizer Codebase Analysis ===\n");
    out.push_str(&format!("Project:      {}\n", ir.project_name));
    out.push_str(&format!("Root Path:    {}\n", ir.root_path));
    out.push_str(&format!("Language:     {}\n", ir.primary_language.as_str()));
    out.push_str(&format!("Project Kind: {}\n", ir.project_kind.as_str()));
    out.push_str(&format!(
        "Frameworks:   {}\n",
        if ir.detected_frameworks.is_empty() {
            "none".to_string()
        } else {
            ir.detected_frameworks.join(", ")
        }
    ));
    out.push_str(&format!(
        "Files/Lines:  {} files, {} lines\n",
        ir.total_files, ir.total_lines
    ));
    out.push_str(&format!(
        "Inventory:    {} modules, {} routes, {} assets, {} dependencies\n",
        ir.modules.len(),
        ir.routes.len(),
        ir.assets.len(),
        ir.dependencies.len()
    ));

    if !ir.language_breakdown.is_empty() {
        out.push_str("\nLanguages:\n");
        for (lang, count) in &ir.language_breakdown {
            out.push_str(&format!("  - {}: {} file(s)\n", lang, count));
        }
    }

    if !ir.modules.is_empty() {
        out.push_str("\nModules:\n");
        for m in &ir.modules {
            let entry_tag = if m.is_entrypoint { " [entrypoint]" } else { "" };
            out.push_str(&format!(
                "  - {} ({}, {} lines, {} structs, {} fns, {} routes){}\n",
                m.relative_path,
                m.language.as_str(),
                m.line_count,
                m.structs.len(),
                m.functions.len(),
                m.routes.len(),
                entry_tag
            ));
        }
    }

    if !ir.routes.is_empty() {
        out.push_str("\nHTTP Routes:\n");
        for r in &ir.routes {
            out.push_str(&format!(
                "  - {:6} {:24} -> {} ({})\n",
                r.method,
                r.path,
                r.handler_name,
                r.response_kind.as_str()
            ));
        }
    }

    out
}

fn format_generation_summary(
    ir: &CodebaseIR,
    rust_project_name: &str,
    runtime: TargetRuntime,
    report: &GenerationReport,
) -> String {
    let mut out = String::new();
    out.push_str("=== Rustifinizer Conversion Complete ===\n");
    out.push_str(&format!(
        "Source:       {} ({}, {})\n",
        ir.project_name,
        ir.primary_language.as_str(),
        ir.project_kind.as_str()
    ));
    out.push_str(&format!("Rust Crate:   {}\n", rust_project_name));
    out.push_str(&format!("Runtime Mode: {}\n", runtime.as_str()));
    out.push_str(&format!("Output Dir:   {}\n", report.output_dir));
    out.push_str(&format!(
        "Generated:    {} files, {} assets copied\n",
        report.generated_files.len(),
        report.copied_assets.len()
    ));
    out.push_str(&format!(
        "1-to-1 Map:   {} routes, {} structs, {} functions\n",
        report.routes_generated, report.structs_generated, report.functions_generated
    ));

    if !report.generated_files.is_empty() {
        out.push_str("\nGenerated Files:\n");
        for f in &report.generated_files {
            out.push_str(&format!("  + {}\n", f));
        }
    }

    if !report.warnings.is_empty() {
        out.push_str("\nWarnings:\n");
        for w in &report.warnings {
            out.push_str(&format!("  ! {}\n", w));
        }
    }

    out
}

fn format_verification_report(report: &VerificationReport, strict: bool) -> String {
    let mut out = String::new();
    let overall = if verification_passed(report, strict) {
        "PASS"
    } else {
        "FAIL"
    };

    out.push_str("=== Rustifinizer Verification Report ===\n");
    out.push_str(&format!("Project Dir:   {}\n", report.project_dir));
    out.push_str(&format!("Overall:       {}\n", overall));
    out.push_str(&format!(
        "cargo check:   {}\n",
        if report.cargo_check_passed {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    out.push_str(&format!(
        "cargo test:    {}\n",
        if report.cargo_test_passed {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    out.push_str(&format!(
        "Route Parity:  {:.1}%\n",
        report.route_parity_ratio * 100.0
    ));
    out.push_str(&format!(
        "Symbol Parity: {:.1}%\n",
        report.symbol_parity_ratio * 100.0
    ));
    if report.stubs_remaining > 0 {
        out.push_str(&format!(
            "Stubs Left:    {} (implement via LLM agent skill, then re-run with --strict)\n",
            report.stubs_remaining
        ));
    } else {
        out.push_str("Stubs Left:    0\n");
    }

    if !report.missing_routes.is_empty() {
        out.push_str("\nMissing Routes:\n");
        for r in &report.missing_routes {
            out.push_str(&format!("  - {}\n", r));
        }
    }

    if !report.missing_symbols.is_empty() {
        out.push_str("\nMissing Symbols:\n");
        for s in &report.missing_symbols {
            out.push_str(&format!("  - {}\n", s));
        }
    }

    if !report.cargo_check_passed && !report.compiler_stderr.trim().is_empty() {
        out.push_str("\nCompiler Diagnostics:\n");
        out.push_str(report.compiler_stderr.trim());
        out.push('\n');
    }

    if report.cargo_check_passed && !report.cargo_test_passed {
        if !report.test_stdout.trim().is_empty() {
            out.push_str("\nTest Output:\n");
            out.push_str(report.test_stdout.trim());
            out.push('\n');
        }
        if !report.test_stderr.trim().is_empty() {
            out.push_str("\nTest Diagnostics:\n");
            out.push_str(report.test_stderr.trim());
            out.push('\n');
        }
    }

    out
}

fn usage_summary() -> &'static str {
    "Usage: rustifinizer <command> [options]\nRun 'rustifinizer --help' for detailed usage."
}

fn help_text(topic: Option<&str>) -> String {
    match topic {
        Some("analyze") => "\
rustifinizer analyze <path> [--json]

Analyze a source codebase and extract its language-agnostic Intermediate Representation (IR).

OPTIONS:
  --json       Output full CodebaseIR as formatted JSON
  -h, --help   Show this help message"
            .to_string(),
        Some("plan") => "\
rustifinizer plan <path> [--out <file.md>] [--json]

Analyze a codebase and generate an idiomatic Rust architecture blueprint.

OPTIONS:
  --out, -o <file>  Write ARCHITECTURE.md (or JSON with --json) to a file
  --json            Output ArchitecturePlan as formatted JSON
  -h, --help        Show this help message"
            .to_string(),
        Some("convert") => "\
rustifinizer convert <source_path> -o <output_path> [options]

Run the deterministic scaffolding pipeline: analyze -> plan -> generate compiling Rust skeleton
with 1-to-1 route/symbol traceability and preserved source comments for LLM porting.

OPTIONS:
  -o, --output <dir>         Target directory for the generated Rust project (required)
  --runtime <mode>           Target runtime: 'idiomatic' (default) or 'standalone'
  --verify                   Run cargo check, cargo test, and structural parity verification
  --no-assets                Skip copying static assets and templates
  --no-tests                 Skip generating parity smoke tests
  -h, --help                 Show this help message"
            .to_string(),
        Some("verify") => "\
rustifinizer verify <source_path> <generated_rust_path> [--strict] [--json]

Verify a Rust port against its source codebase (cargo check, cargo test, route/symbol parity,
and remaining unimplemented stubs). Exits non-zero if verification fails.

OPTIONS:
  --strict     Also fail if any unimplemented scaffold stubs or todo!() markers remain
  --json       Output VerificationReport as formatted JSON
  -h, --help   Show this help message"
            .to_string(),
        Some("serve") => "\
rustifinizer serve [--port <port>]

Start the interactive Rustifinizer Web Dashboard.

OPTIONS:
  --port, -p <port>   Port to bind on 127.0.0.1 (default: 3737)
  -h, --help          Show this help message"
            .to_string(),
        _ => format!(
            "\
rustifinizer {VERSION}
Agentic Rust migration skill & deterministic scaffolding/verification toolkit: analyze a codebase,
design its Rust architecture, generate a compiling 1-to-1 scaffold, and verify LLM-ported logic.

USAGE:
  rustifinizer <command> [options]

COMMANDS:
  analyze <path> [--json]
      Inspect a codebase and print an analysis summary or JSON IR.
  plan <path> [--out <file.md>] [--json]
      Generate an idiomatic Rust architecture blueprint (ARCHITECTURE.md or JSON).
  convert <source_path> -o <output_path> [options]
      Generate a compiling Rust scaffold with 1-to-1 route/symbol traceability for LLM porting.
  verify <source_path> <generated_rust_path> [--strict] [--json]
      Run cargo check, cargo test, route/symbol parity, and remaining stub checks.
  serve [--port 3737]
      Launch the interactive Rustifinizer web dashboard.

GLOBAL OPTIONS:
  -h, --help      Print help information (or 'rustifinizer <command> --help')
  -V, --version   Print version information"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustifinizer_core::{ProjectKind, RouteIR, ResponseKind, SourceLanguage};
    use std::collections::BTreeMap;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(&[]).unwrap(), Command::Help { topic: None });
        assert_eq!(
            parse_args(&vec_s(&["--help"])).unwrap(),
            Command::Help { topic: None }
        );
        assert_eq!(
            parse_args(&vec_s(&["-h"])).unwrap(),
            Command::Help { topic: None }
        );
        assert_eq!(parse_args(&vec_s(&["--version"])).unwrap(), Command::Version);
        assert_eq!(parse_args(&vec_s(&["-V"])).unwrap(), Command::Version);
        assert_eq!(
            parse_args(&vec_s(&["convert", "--help"])).unwrap(),
            Command::Help {
                topic: Some("convert".into())
            }
        );
    }

    #[test]
    fn parses_analyze_and_plan() {
        assert_eq!(
            parse_args(&vec_s(&["analyze", "./examples/python-webapp", "--json"])).unwrap(),
            Command::Analyze {
                path: PathBuf::from("./examples/python-webapp"),
                json: true,
            }
        );

        assert_eq!(
            parse_args(&vec_s(&[
                "plan",
                "./examples/cpp-engine",
                "--out",
                "ARCHITECTURE.md",
            ]))
            .unwrap(),
            Command::Plan {
                path: PathBuf::from("./examples/cpp-engine"),
                out: Some(PathBuf::from("ARCHITECTURE.md")),
                json: false,
            }
        );

        assert!(parse_args(&vec_s(&["analyze"])).is_err());
        assert!(parse_args(&vec_s(&["plan", "./src", "--out"])).is_err());
    }

    #[test]
    fn parses_convert_all_flags() {
        let cmd = parse_args(&vec_s(&[
            "convert",
            "./examples/python-webapp",
            "-o",
            "./out/py-rust",
            "--runtime",
            "standalone",
            "--verify",
            "--no-assets",
            "--no-tests",
            "--llm-endpoint",
            "http://localhost:11434/v1",
            "--llm-model",
            "qwen2.5-coder",
        ]))
        .unwrap();

        assert_eq!(
            cmd,
            Command::Convert {
                source_path: PathBuf::from("./examples/python-webapp"),
                output_path: PathBuf::from("./out/py-rust"),
                runtime: TargetRuntime::Standalone,
                verify: true,
                copy_assets: false,
                generate_tests: false,
                llm_endpoint: Some("http://localhost:11434/v1".into()),
                llm_model: Some("qwen2.5-coder".into()),
            }
        );
    }

    #[test]
    fn parses_convert_defaults_and_errors() {
        let cmd = parse_args(&vec_s(&["convert", "./src", "-o", "./out"])).unwrap();
        assert_eq!(
            cmd,
            Command::Convert {
                source_path: PathBuf::from("./src"),
                output_path: PathBuf::from("./out"),
                runtime: TargetRuntime::Idiomatic,
                verify: false,
                copy_assets: true,
                generate_tests: true,
                llm_endpoint: None,
                llm_model: None,
            }
        );

        assert!(parse_args(&vec_s(&["convert", "./src"])).is_err());
        assert!(parse_args(&vec_s(&[
            "convert",
            "./src",
            "-o",
            "./out",
            "--runtime",
            "invalid"
        ]))
        .is_err());
    }

    #[test]
    fn parses_verify_and_serve() {
        assert_eq!(
            parse_args(&vec_s(&["verify", "./src", "./out"])).unwrap(),
            Command::Verify {
                source_path: PathBuf::from("./src"),
                generated_rust_path: PathBuf::from("./out"),
                json: false,
                strict: false,
            }
        );
        assert_eq!(
            parse_args(&vec_s(&["verify", "./src", "./out", "--strict", "--json"])).unwrap(),
            Command::Verify {
                source_path: PathBuf::from("./src"),
                generated_rust_path: PathBuf::from("./out"),
                json: true,
                strict: true,
            }
        );

        assert_eq!(
            parse_args(&vec_s(&["serve"])).unwrap(),
            Command::Serve { port: 3737 }
        );
        assert_eq!(
            parse_args(&vec_s(&["serve", "--port", "8080"])).unwrap(),
            Command::Serve { port: 8080 }
        );
        assert!(parse_args(&vec_s(&["serve", "--port", "0"])).is_err());
        assert!(parse_args(&vec_s(&["serve", "--port", "abc"])).is_err());
    }

    #[test]
    fn formats_summaries_and_verification_status() {
        let mut lang_map = BTreeMap::new();
        lang_map.insert("python".to_string(), 3);

        let ir = CodebaseIR {
            project_name: "demo_app".into(),
            root_path: "./demo_app".into(),
            primary_language: SourceLanguage::Python,
            project_kind: ProjectKind::FullstackWebsite,
            detected_frameworks: vec!["flask".into()],
            language_breakdown: lang_map,
            modules: vec![],
            assets: vec![],
            dependencies: vec![],
            routes: vec![RouteIR {
                method: "GET".into(),
                path: "/api/health".into(),
                handler_name: "health".into(),
                source_file: "app.py".into(),
                response_kind: ResponseKind::Json,
                template_or_asset: None,
                body_lines: vec![],
            }],
            total_files: 3,
            total_lines: 120,
        };

        let summary = format_analyze_summary(&ir);
        assert!(summary.contains("demo_app"));
        assert!(summary.contains("/api/health"));

        let pass_report = VerificationReport {
            project_dir: "./out".into(),
            cargo_check_passed: true,
            cargo_test_passed: true,
            route_parity_ratio: 1.0,
            symbol_parity_ratio: 1.0,
            stubs_remaining: 0,
            missing_routes: vec![],
            missing_symbols: vec![],
            compiler_stdout: String::new(),
            compiler_stderr: String::new(),
            test_stdout: String::new(),
            test_stderr: String::new(),
        };
        assert!(verification_passed(&pass_report, false));
        assert!(verification_passed(&pass_report, true));
        assert!(format_verification_report(&pass_report, true).contains("Overall:       PASS"));

        let stubbed_report = VerificationReport {
            stubs_remaining: 3,
            ..pass_report.clone()
        };
        assert!(verification_passed(&stubbed_report, false));
        assert!(!verification_passed(&stubbed_report, true));
        assert!(format_verification_report(&stubbed_report, true).contains("Stubs Left:    3"));

        let fail_report = VerificationReport {
            missing_routes: vec!["POST /api/tasks".into()],
            route_parity_ratio: 0.5,
            ..pass_report
        };
        assert!(!verification_passed(&fail_report, false));
        let rendered_fail = format_verification_report(&fail_report, false);
        assert!(rendered_fail.contains("Overall:       FAIL"));
        assert!(rendered_fail.contains("POST /api/tasks"));
    }
}
