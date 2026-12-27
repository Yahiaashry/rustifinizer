pub mod llm;
pub mod translate;
pub mod types;
pub mod web_gen;

use crate::llm::{select_backend, RefinementRequest};
use crate::translate::{escape_str_literal, translate_module, TranslatedModule};
use crate::types::{default_value_for_type, TypeContext};
use crate::web_gen::{
    effective_routes, generate_cargo_toml, generate_idiomatic_routes_rs,
    generate_idiomatic_web_main_rs, generate_standalone_server_rs, generate_standalone_web_main_rs,
    sample_test_path,
};
use rustifinizer_core::{
    to_pascal_case, to_snake_case, ArchitecturePlan, CodebaseIR, CodegenConfig, GenerationReport,
    ModuleIR, ResponseKind, Result, TargetRuntime,
};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

/// Generate a complete, compiling Rust project from a `CodebaseIR` and `ArchitecturePlan`.
pub fn generate_rust_project(
    ir: &CodebaseIR,
    plan: &ArchitecturePlan,
    output_dir: &Path,
    config: &CodegenConfig,
) -> Result<GenerationReport> {
    fs::create_dir_all(output_dir)?;
    let src_dir = output_dir.join("src");
    fs::create_dir_all(&src_dir)?;

    let crate_name = sanitize_crate_name(&plan.rust_project_name, &ir.project_name);
    let lib_ident = to_snake_case(&crate_name);
    let is_web = plan.has_web_server || !ir.routes.is_empty();

    let mut generated_files: Vec<String> = Vec::new();
    let mut copied_assets: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut total_structs = 0usize;
    let mut total_functions = 0usize;

    // 1. Determine unique Rust module names for every ModuleIR (avoiding reserved/web module collisions).
    let mut reserved_mods: HashSet<String> = HashSet::new();
    reserved_mods.insert("lib".to_string());
    reserved_mods.insert("main".to_string());
    if is_web {
        match config.target_runtime {
            TargetRuntime::Standalone => {
                reserved_mods.insert("server".to_string());
            }
            TargetRuntime::Idiomatic => {
                reserved_mods.insert("routes".to_string());
            }
        }
    }

    let plan_mod_map: BTreeMap<&str, &str> = plan
        .module_mappings
        .iter()
        .map(|m| (m.source_path.as_str(), m.rust_module_name.as_str()))
        .collect();

    let mut used_mod_names = reserved_mods.clone();
    let mut resolved_modules: Vec<(&ModuleIR, String)> = Vec::new();
    let mut struct_modules: BTreeMap<String, String> = BTreeMap::new();

    for module in &ir.modules {
        let base = plan_mod_map
            .get(module.relative_path.as_str())
            .copied()
            .unwrap_or(&module.module_name);
        let snake = to_snake_case(base);
        let mod_name = unique_mod_name(&snake, &mut used_mod_names);
        for s in &module.structs {
            let pascal = to_pascal_case(&s.name);
            struct_modules
                .entry(pascal)
                .or_insert_with(|| mod_name.clone());
        }
        resolved_modules.push((module, mod_name));
    }

    // Optional LLM refinement backend (no-op by default)
    let refinement_backend =
        select_backend(config.llm_endpoint.as_deref(), config.llm_model.as_deref());

    // 2. Translate & write every source module into `src/<mod_name>.rs`
    let mut translated_modules: Vec<(String, &ModuleIR, TranslatedModule)> = Vec::new();
    for (module, mod_name) in &resolved_modules {
        let ctx = TypeContext::new(mod_name.clone(), struct_modules.clone());
        let mut translated = translate_module(module, &ctx);

        if config.llm_endpoint.is_some() {
            let req = RefinementRequest {
                source_language: module.language.clone(),
                symbol_name: mod_name.clone(),
                source_code: module.raw_source.clone(),
                draft_rust_code: translated.rust_source.clone(),
                expected_signature: format!("module {}", mod_name),
                context_notes: vec![format!("source={}", module.relative_path)],
            };
            match refinement_backend.refine(&req) {
                Ok(resp) if resp.modified => {
                    translated.rust_source = resp.refined_rust_code;
                }
                Ok(_) => {}
                Err(err) => warnings.push(format!("Refinement skipped for {}: {}", mod_name, err)),
            }
        }

        let rel_file = format!("src/{}.rs", mod_name);
        fs::write(output_dir.join(&rel_file), &translated.rust_source)?;
        generated_files.push(rel_file);
        total_structs += translated.structs_generated;
        total_functions += translated.functions_generated;
        translated_modules.push((mod_name.clone(), module, translated));
    }

    // 3. Web server generation when applicable
    let routes = effective_routes(ir, plan);
    let routes_generated = if is_web { routes.len() } else { 0 };
    if is_web {
        match config.target_runtime {
            TargetRuntime::Idiomatic => {
                let routes_rs = generate_idiomatic_routes_rs(ir, plan);
                fs::write(src_dir.join("routes.rs"), routes_rs)?;
                generated_files.push("src/routes.rs".to_string());
            }
            TargetRuntime::Standalone => {
                let server_rs = generate_standalone_server_rs(ir, plan);
                fs::write(src_dir.join("server.rs"), server_rs)?;
                generated_files.push("src/server.rs".to_string());
            }
        }
    }

    // 4. Write `Cargo.toml`
    let cargo_toml = generate_cargo_toml(&crate_name, ir, plan, config.target_runtime, is_web);
    fs::write(output_dir.join("Cargo.toml"), cargo_toml)?;
    generated_files.push("Cargo.toml".to_string());

    // 5. Write `src/lib.rs`
    let lib_rs = generate_lib_rs(&translated_modules, is_web, config.target_runtime);
    fs::write(src_dir.join("lib.rs"), lib_rs)?;
    generated_files.push("src/lib.rs".to_string());

    // 6. Write `src/main.rs`
    let main_rs = if is_web {
        match config.target_runtime {
            TargetRuntime::Idiomatic => generate_idiomatic_web_main_rs(&crate_name),
            TargetRuntime::Standalone => generate_standalone_web_main_rs(&crate_name),
        }
    } else {
        generate_non_web_main_rs(&crate_name, &ir.project_name, &translated_modules)
    };
    fs::write(src_dir.join("main.rs"), main_rs)?;
    generated_files.push("src/main.rs".to_string());

    // 7. Copy static assets & templates preserving directory structure
    if config.copy_static_assets {
        let root_path = Path::new(&ir.root_path);
        let assets_out = output_dir.join("assets");
        for asset in &ir.assets {
            let rel_clean = asset.relative_path.trim_start_matches(['/', '\\']);
            let src_file = root_path.join(rel_clean);
            let dst_file = assets_out.join(rel_clean);
            if src_file.is_file() {
                if let Some(parent) = dst_file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&src_file, &dst_file)?;
                copied_assets.push(format!("assets/{}", rel_clean.replace('\\', "/")));
            } else {
                warnings.push(format!(
                    "Asset '{}' not found at '{}'; skipped copy.",
                    asset.relative_path,
                    src_file.display()
                ));
            }
        }
    }

    // 8. Generate `MIGRATION_MAP.md`
    if config.generate_migration_map {
        let map_md = generate_migration_map_md(ir, plan, &translated_modules, &copied_assets, is_web, config.target_runtime);
        fs::write(output_dir.join("MIGRATION_MAP.md"), map_md)?;
        generated_files.push("MIGRATION_MAP.md".to_string());
    }

    // 9. Generate `README.md`
    let readme_md = generate_readme_md(&crate_name, ir, plan, config.target_runtime, is_web);
    fs::write(output_dir.join("README.md"), readme_md)?;
    generated_files.push("README.md".to_string());

    // 10. Generate `tests/parity_tests.rs`
    if config.generate_tests {
        let tests_dir = output_dir.join("tests");
        fs::create_dir_all(&tests_dir)?;
        let parity_rs = generate_parity_tests_rs(
            &lib_ident,
            &translated_modules,
            &routes,
            is_web,
            config.target_runtime,
        );
        fs::write(tests_dir.join("parity_tests.rs"), parity_rs)?;
        generated_files.push("tests/parity_tests.rs".to_string());
    }

    Ok(GenerationReport {
        output_dir: output_dir.to_string_lossy().to_string(),
        generated_files,
        copied_assets,
        routes_generated,
        structs_generated: total_structs,
        functions_generated: total_functions,
        warnings,
    })
}

fn sanitize_crate_name(plan_name: &str, ir_name: &str) -> String {
    let raw = if !plan_name.trim().is_empty() {
        plan_name
    } else {
        ir_name
    };
    let snake = to_snake_case(raw);
    let hyphenated = snake.replace('_', "-");
    if hyphenated.is_empty() {
        "rustifinized-app".to_string()
    } else {
        hyphenated
    }
}

fn unique_mod_name(base: &str, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let suffixed = format!("{}_mod", base);
    if used.insert(suffixed.clone()) {
        return suffixed;
    }
    let mut i = 2usize;
    loop {
        let cand = format!("{}_{}", base, i);
        if used.insert(cand.clone()) {
            return cand;
        }
        i += 1;
    }
}

fn generate_lib_rs(
    translated_modules: &[(String, &ModuleIR, TranslatedModule)],
    is_web: bool,
    runtime: TargetRuntime,
) -> String {
    let mut out = String::new();
    out.push_str("//! Generated Rust library root.\n");
    out.push_str("#![allow(dead_code, unused_imports)]\n\n");
    for (mod_name, _, _) in translated_modules {
        out.push_str(&format!("pub mod {};\n", mod_name));
    }
    if is_web {
        match runtime {
            TargetRuntime::Standalone => out.push_str("pub mod server;\n"),
            TargetRuntime::Idiomatic => out.push_str("pub mod routes;\n"),
        }
    }
    out
}

fn generate_non_web_main_rs(
    crate_name: &str,
    project_name: &str,
    translated_modules: &[(String, &ModuleIR, TranslatedModule)],
) -> String {
    let lib_ident = to_snake_case(crate_name);
    let mut out = String::new();
    out.push_str("//! Generated binary entrypoint.\n\n");
    out.push_str("fn main() {\n");

    // Look for an entrypoint module with a zero-arg `main` function.
    let mut invoked = false;
    for (mod_name, module, translated) in translated_modules {
        if module.is_entrypoint {
            for (fname, params, _) in &translated.generated_fn_names {
                if fname == "main" && params.is_empty() {
                    out.push_str(&format!("    let _ = {}::{}::main();\n", lib_ident, mod_name));
                    invoked = true;
                    break;
                }
            }
        }
        if invoked {
            break;
        }
    }

    if !invoked {
        out.push_str(&format!(
            "    println!(\"{} (Rust port) initialized.\");\n",
            escape_str_literal(project_name)
        ));
    }
    out.push_str("}\n");
    out
}

fn generate_migration_map_md(
    ir: &CodebaseIR,
    plan: &ArchitecturePlan,
    translated_modules: &[(String, &ModuleIR, TranslatedModule)],
    copied_assets: &[String],
    is_web: bool,
    runtime: TargetRuntime,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Migration Map: `{}`\n\n", ir.project_name));
    out.push_str(&format!(
        "- **Primary source language**: `{}`\n",
        ir.primary_language.as_str()
    ));
    out.push_str(&format!(
        "- **Target runtime**: `{}`\n",
        runtime.as_str()
    ));
    out.push_str(&format!("- **Web server**: `{}`\n\n", is_web));

    out.push_str("## Module Traceability (1-to-1)\n\n");
    out.push_str("| Source File | Rust File | Structs | Functions |\n");
    out.push_str("| --- | --- | ---: | ---: |\n");
    for (mod_name, module, translated) in translated_modules {
        out.push_str(&format!(
            "| `{}` | `src/{}.rs` | {} | {} |\n",
            module.relative_path,
            mod_name,
            translated.structs_generated,
            translated.functions_generated
        ));
    }
    out.push('\n');

    if !ir.routes.is_empty() {
        out.push_str("## HTTP Route Parity (1-to-1)\n\n");
        out.push_str("| Method | Path | Source Handler | Response Kind | Source File |\n");
        out.push_str("| --- | --- | --- | --- | --- |\n");
        for r in &ir.routes {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | `{}` | `{}` |\n",
                r.method.to_ascii_uppercase(),
                r.path,
                r.handler_name,
                r.response_kind.as_str(),
                r.source_file
            ));
        }
        out.push('\n');
    }

    if !plan.crate_mappings.is_empty() {
        out.push_str("## Dependency Mappings\n\n");
        out.push_str("| Source Dependency | Rust Crate | Version | Rationale |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for cm in &plan.crate_mappings {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | {} |\n",
                cm.source_dependency, cm.rust_crate, cm.version, cm.rationale
            ));
        }
        out.push('\n');
    }

    if !copied_assets.is_empty() {
        out.push_str("## Preserved Static Assets & Templates\n\n");
        for a in copied_assets {
            out.push_str(&format!("- `{}`\n", a));
        }
        out.push('\n');
    }

    out
}

fn generate_readme_md(
    crate_name: &str,
    ir: &CodebaseIR,
    plan: &ArchitecturePlan,
    runtime: TargetRuntime,
    is_web: bool,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {} (Rust Port)\n\n", ir.project_name));
    out.push_str(&format!(
        "Automatically converted from `{}` to Rust by **Rustifinizer** (`{}` runtime).\n\n",
        ir.primary_language.as_str(),
        runtime.as_str()
    ));
    out.push_str("## Architecture\n\n");
    out.push_str(&format!("- **Crate**: `{}`\n", crate_name));
    out.push_str(&format!("- **Layout**: `{}`\n", plan.layout.as_str()));
    out.push_str(&format!("- **Web Server**: `{}` ({})\n", is_web, plan.web_framework));
    out.push_str(&format!("- **Error Strategy**: {}\n", plan.error_strategy));
    out.push_str(&format!("- **Concurrency Strategy**: {}\n\n", plan.concurrency_strategy));
    out.push_str("## Quickstart\n\n");
    out.push_str("```bash\ncargo check\ncargo test\ncargo run\n```\n");
    out
}

fn generate_parity_tests_rs(
    lib_ident: &str,
    translated_modules: &[(String, &ModuleIR, TranslatedModule)],
    routes: &[rustifinizer_core::RouteIR],
    is_web: bool,
    runtime: TargetRuntime,
) -> String {
    let mut out = String::new();
    out.push_str("//! Automated 1-to-1 parity tests generated by Rustifinizer.\n\n");

    // 1. Struct instantiation parity test
    out.push_str("#[test]\n");
    out.push_str("fn test_generated_structs_instantiate() {\n");
    for (mod_name, _, translated) in translated_modules {
        for sname in &translated.generated_struct_names {
            out.push_str(&format!(
                "    let _instance = {}::{}::{}::default();\n",
                lib_ident, mod_name, sname
            ));
        }
    }
    out.push_str("}\n\n");

    // 2. Function invocation parity test (invokes translated functions with safe defaults)
    out.push_str("#[test]\n");
    out.push_str("fn test_generated_functions_callable() {\n");
    for (mod_name, _, translated) in translated_modules {
        for (fname, params, _) in &translated.generated_fn_names {
            // Avoid calling functions named `main` or `exit` that might have side effects
            if fname == "main" {
                continue;
            }
            let args: Vec<String> = params
                .iter()
                .map(|(_, ty)| default_value_for_type(ty))
                .collect();
            out.push_str(&format!(
                "    let _ = {}::{}::{}({});\n",
                lib_ident,
                mod_name,
                fname,
                args.join(", ")
            ));
        }
    }
    out.push_str("}\n\n");

    // 3. Standalone HTTP route parity tests (every single route verified via dispatch_request)
    if is_web && runtime == TargetRuntime::Standalone {
        out.push_str("#[test]\n");
        out.push_str("fn test_all_http_routes_parity() {\n");
        out.push_str(&format!(
            "    assert_eq!({}::server::registered_routes().len(), {});\n",
            lib_ident,
            routes.len()
        ));
        for r in routes {
            let method = escape_str_literal(&r.method.to_ascii_uppercase());
            let test_path = escape_str_literal(&sample_test_path(&r.path));
            let expected_status = if r.response_kind == ResponseKind::Redirect {
                302u16
            } else {
                200u16
            };
            let expected_ct_prefix = match r.response_kind {
                ResponseKind::Json => "application/json",
                ResponseKind::Html => "text/html",
                ResponseKind::Text => "text/plain",
                ResponseKind::Redirect => "text/plain",
                ResponseKind::StaticFile => "",
            };
            out.push_str(&format!(
                "    let (status, ct, _body) = {}::server::dispatch_request(\"{}\", \"{}\", \"\");\n",
                lib_ident, method, test_path
            ));
            out.push_str(&format!(
                "    assert_eq!(status, {}, \"route {} {} failed\");\n",
                expected_status, method, test_path
            ));
            if !expected_ct_prefix.is_empty() {
                out.push_str(&format!(
                    "    assert!(ct.starts_with(\"{}\"), \"unexpected content-type {{}} for {} {}\", ct);\n",
                    expected_ct_prefix, method, test_path
                ));
            }
        }
        out.push_str(&format!(
            "    let (not_found_status, _, _) = {}::server::dispatch_request(\"GET\", \"/__nonexistent_parity_probe__\", \"\");\n",
            lib_ident
        ));
        out.push_str("    assert_eq!(not_found_status, 404);\n");
        out.push_str("}\n");
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustifinizer_core::{
        AssetFileIR, ConstantIR, CrateMapping, FieldIR, FunctionIR, ModuleMapping, ParamIR,
        ProjectKind, RouteIR, SourceLanguage, StructIR, WorkspaceLayout,
    };
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("rustifinizer_codegen_{}_{}", label, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_e2e_standalone_python_web_app_compiles_and_passes_tests() {
        let src_dir = unique_temp_dir("py_web_src");
        let out_dir = unique_temp_dir("py_web_out");
        let gen_target = out_dir.join("target_check");

        // Create real HTML & CSS static assets in src_dir
        fs::create_dir_all(src_dir.join("templates")).unwrap();
        fs::create_dir_all(src_dir.join("static")).unwrap();
        fs::write(
            src_dir.join("templates/index.html"),
            "<!doctype html><html><body><h1>Hello Python Web</h1></body></html>",
        )
        .unwrap();
        fs::write(src_dir.join("static/style.css"), "body { color: #222; }").unwrap();

        let ir = CodebaseIR {
            project_name: "FlaskDemoApp".into(),
            root_path: src_dir.to_string_lossy().to_string(),
            primary_language: SourceLanguage::Python,
            project_kind: ProjectKind::FullstackWebsite,
            detected_frameworks: vec!["flask".into()],
            language_breakdown: BTreeMap::from([("python".into(), 2)]),
            modules: vec![
                ModuleIR {
                    relative_path: "models.py".into(),
                    module_name: "models".into(),
                    language: SourceLanguage::Python,
                    line_count: 25,
                    imports: vec![],
                    structs: vec![StructIR {
                        name: "Product".into(),
                        fields: vec![
                            FieldIR {
                                name: "name".into(),
                                source_type: Some("str".into()),
                                default_value: None,
                            },
                            FieldIR {
                                name: "price".into(),
                                source_type: Some("float".into()),
                                default_value: Some("0.0".into()),
                            },
                            FieldIR {
                                name: "quantity".into(),
                                source_type: Some("int".into()),
                                default_value: Some("1".into()),
                            },
                        ],
                        methods: vec![FunctionIR {
                            name: "total_cost".into(),
                            params: vec![ParamIR {
                                name: "self".into(),
                                source_type: None,
                                default_value: None,
                            }],
                            return_type: Some("float".into()),
                            is_async: false,
                            is_public: true,
                            body_lines: vec!["        return self.price * self.quantity".into()],
                            doc: Some("Compute total product cost".into()),
                            line_start: 8,
                            line_end: 10,
                        }],
                        base_types: vec![],
                        doc: Some("Storefront product".into()),
                        line_start: 1,
                    }],
                    functions: vec![FunctionIR {
                        name: "apply_discount".into(),
                        params: vec![
                            ParamIR {
                                name: "amount".into(),
                                source_type: Some("float".into()),
                                default_value: None,
                            },
                            ParamIR {
                                name: "percent".into(),
                                source_type: Some("float".into()),
                                default_value: None,
                            },
                        ],
                        return_type: Some("float".into()),
                        is_async: false,
                        is_public: true,
                        body_lines: vec![
                            "    if percent <= 0.0:".into(),
                            "        return amount".into(),
                            "    return amount - (amount * percent / 100.0)".into(),
                        ],
                        doc: None,
                        line_start: 12,
                        line_end: 17,
                    }],
                    constants: vec![ConstantIR {
                        name: "DEFAULT_CURRENCY".into(),
                        source_type: Some("str".into()),
                        value: "\"USD\"".into(),
                    }],
                    routes: vec![],
                    is_entrypoint: false,
                    raw_source: String::new(),
                },
                ModuleIR {
                    relative_path: "app.py".into(),
                    module_name: "app".into(),
                    language: SourceLanguage::Python,
                    line_count: 30,
                    imports: vec!["flask".into()],
                    structs: vec![],
                    functions: vec![FunctionIR {
                        name: "greet".into(),
                        params: vec![ParamIR {
                            name: "name".into(),
                            source_type: Some("str".into()),
                            default_value: None,
                        }],
                        return_type: Some("str".into()),
                        is_async: false,
                        is_public: true,
                        body_lines: vec![
                            "    print('Greeting user')".into(),
                            "    return 'Hello, ' + name".into(),
                        ],
                        doc: None,
                        line_start: 1,
                        line_end: 4,
                    }],
                    constants: vec![],
                    routes: vec![],
                    is_entrypoint: true,
                    raw_source: String::new(),
                },
            ],
            assets: vec![
                AssetFileIR {
                    relative_path: "templates/index.html".into(),
                    kind: "html".into(),
                    size_bytes: 66,
                },
                AssetFileIR {
                    relative_path: "static/style.css".into(),
                    kind: "css".into(),
                    size_bytes: 21,
                },
            ],
            dependencies: vec![],
            routes: vec![
                RouteIR {
                    method: "GET".into(),
                    path: "/".into(),
                    handler_name: "home".into(),
                    source_file: "app.py".into(),
                    response_kind: ResponseKind::Html,
                    template_or_asset: Some("templates/index.html".into()),
                    body_lines: vec![],
                },
                RouteIR {
                    method: "GET".into(),
                    path: "/api/products/<int:id>".into(),
                    handler_name: "get_product".into(),
                    source_file: "app.py".into(),
                    response_kind: ResponseKind::Json,
                    template_or_asset: None,
                    body_lines: vec![],
                },
                RouteIR {
                    method: "POST".into(),
                    path: "/api/orders".into(),
                    handler_name: "create_order".into(),
                    source_file: "app.py".into(),
                    response_kind: ResponseKind::Json,
                    template_or_asset: None,
                    body_lines: vec![],
                },
            ],
            total_files: 4,
            total_lines: 55,
        };

        let plan = ArchitecturePlan {
            rust_project_name: "flask_demo_app".into(),
            layout: WorkspaceLayout::SingleLibraryAndBinary,
            async_runtime: false,
            has_web_server: true,
            web_framework: "standalone-std-http".into(),
            error_strategy: "Result<T, String>".into(),
            concurrency_strategy: "std::thread per connection".into(),
            architecture_rationale: vec!["Standalone offline parity".into()],
            crate_mappings: vec![],
            module_mappings: vec![
                ModuleMapping {
                    source_path: "models.py".into(),
                    target_rust_path: "src/models.rs".into(),
                    rust_module_name: "models".into(),
                    target_crate: "flask_demo_app".into(),
                    symbols_mapped: vec!["Product".into(), "apply_discount".into()],
                    routes_mapped: vec![],
                    notes: vec![],
                },
                ModuleMapping {
                    source_path: "app.py".into(),
                    target_rust_path: "src/app.rs".into(),
                    rust_module_name: "app".into(),
                    target_crate: "flask_demo_app".into(),
                    symbols_mapped: vec!["greet".into()],
                    routes_mapped: vec!["/".into(), "/api/products/<int:id>".into()],
                    notes: vec![],
                },
            ],
            preserved_assets: vec!["templates/index.html".into(), "static/style.css".into()],
            route_count: 3,
            symbol_count: 3,
        };

        let config = CodegenConfig {
            target_runtime: TargetRuntime::Standalone,
            copy_static_assets: true,
            generate_tests: true,
            generate_migration_map: true,
            llm_endpoint: None,
            llm_model: None,
        };

        let report = generate_rust_project(&ir, &plan, &out_dir, &config).unwrap();
        assert_eq!(report.routes_generated, 3);
        assert_eq!(report.structs_generated, 1);
        assert_eq!(report.copied_assets.len(), 2);
        assert!(out_dir.join("assets/templates/index.html").is_file());
        assert!(out_dir.join("assets/static/style.css").is_file());
        assert!(out_dir.join("MIGRATION_MAP.md").is_file());
        assert!(out_dir.join("README.md").is_file());

        // Run `cargo check` on the generated Standalone Python web app
        let check = Command::new("cargo")
            .arg("check")
            .arg("--target-dir")
            .arg(&gen_target)
            .current_dir(&out_dir)
            .output()
            .expect("failed to execute cargo check");
        assert!(
            check.status.success(),
            "Generated Python web project failed cargo check:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&check.stdout),
            String::from_utf8_lossy(&check.stderr)
        );

        // Run `cargo test` on the generated Standalone Python web app
        let test = Command::new("cargo")
            .arg("test")
            .arg("--target-dir")
            .arg(&gen_target)
            .current_dir(&out_dir)
            .output()
            .expect("failed to execute cargo test");
        assert!(
            test.status.success(),
            "Generated Python web project failed cargo test:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&test.stdout),
            String::from_utf8_lossy(&test.stderr)
        );

        let _ = fs::remove_dir_all(&src_dir);
        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn test_e2e_standalone_cpp_project_compiles_and_passes_tests() {
        let out_dir = unique_temp_dir("cpp_sys_out");
        let gen_target = out_dir.join("target_check");

        let ir = CodebaseIR {
            project_name: "PhysicsEngine".into(),
            root_path: out_dir.to_string_lossy().to_string(),
            primary_language: SourceLanguage::Cpp,
            project_kind: ProjectKind::SystemsEngine,
            detected_frameworks: vec![],
            language_breakdown: BTreeMap::from([("cpp".into(), 1)]),
            modules: vec![ModuleIR {
                relative_path: "src/vector2.cpp".into(),
                module_name: "vector2".into(),
                language: SourceLanguage::Cpp,
                line_count: 40,
                imports: vec!["<iostream>".into()],
                structs: vec![StructIR {
                    name: "Vec2".into(),
                    fields: vec![
                        FieldIR {
                            name: "x".into(),
                            source_type: Some("double".into()),
                            default_value: Some("0.0".into()),
                        },
                        FieldIR {
                            name: "y".into(),
                            source_type: Some("double".into()),
                            default_value: Some("0.0".into()),
                        },
                    ],
                    methods: vec![FunctionIR {
                        name: "dot".into(),
                        params: vec![
                            ParamIR {
                                name: "ox".into(),
                                source_type: Some("double".into()),
                                default_value: None,
                            },
                            ParamIR {
                                name: "oy".into(),
                                source_type: Some("double".into()),
                                default_value: None,
                            },
                        ],
                        return_type: Some("double".into()),
                        is_async: false,
                        is_public: true,
                        body_lines: vec!["    return x * ox + y * oy;".into()],
                        doc: Some("Dot product".into()),
                        line_start: 10,
                        line_end: 13,
                    }],
                    base_types: vec![],
                    doc: Some("2D physics vector".into()),
                    line_start: 1,
                }],
                functions: vec![
                    FunctionIR {
                        name: "clamp_steps".into(),
                        params: vec![ParamIR {
                            name: "steps".into(),
                            source_type: Some("int".into()),
                            default_value: None,
                        }],
                        return_type: Some("int".into()),
                        is_async: false,
                        is_public: true,
                        body_lines: vec![
                            "    std::cout << \"Steps: \" << steps << std::endl;".into(),
                            "    if (steps < 0) {".into(),
                            "        return 0;".into(),
                            "    }".into(),
                            "    return steps;".into(),
                        ],
                        doc: None,
                        line_start: 20,
                        line_end: 27,
                    },
                    FunctionIR {
                        name: "main".into(),
                        params: vec![],
                        return_type: Some("int".into()),
                        is_async: false,
                        is_public: true,
                        body_lines: vec![
                            "    std::cout << \"PhysicsEngine ready\" << std::endl;".into(),
                            "    return 0;".into(),
                        ],
                        doc: None,
                        line_start: 30,
                        line_end: 34,
                    },
                ],
                constants: vec![ConstantIR {
                    name: "GRAVITY".into(),
                    source_type: Some("double".into()),
                    value: "9.81".into(),
                }],
                routes: vec![],
                is_entrypoint: true,
                raw_source: String::new(),
            }],
            assets: vec![],
            dependencies: vec![],
            routes: vec![],
            total_files: 1,
            total_lines: 40,
        };

        let plan = ArchitecturePlan {
            rust_project_name: "physics_engine".into(),
            layout: WorkspaceLayout::SingleLibraryAndBinary,
            async_runtime: false,
            has_web_server: false,
            web_framework: "none".into(),
            error_strategy: "Result".into(),
            concurrency_strategy: "rayon/std".into(),
            architecture_rationale: vec![],
            crate_mappings: vec![],
            module_mappings: vec![],
            preserved_assets: vec![],
            route_count: 0,
            symbol_count: 3,
        };

        let config = CodegenConfig {
            target_runtime: TargetRuntime::Standalone,
            copy_static_assets: false,
            generate_tests: true,
            generate_migration_map: true,
            llm_endpoint: None,
            llm_model: None,
        };

        let report = generate_rust_project(&ir, &plan, &out_dir, &config).unwrap();
        assert_eq!(report.structs_generated, 1);
        assert_eq!(report.routes_generated, 0);

        let check = Command::new("cargo")
            .arg("check")
            .arg("--target-dir")
            .arg(&gen_target)
            .current_dir(&out_dir)
            .output()
            .expect("failed to execute cargo check");
        assert!(
            check.status.success(),
            "Generated C++ project failed cargo check:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&check.stdout),
            String::from_utf8_lossy(&check.stderr)
        );

        let test = Command::new("cargo")
            .arg("test")
            .arg("--target-dir")
            .arg(&gen_target)
            .current_dir(&out_dir)
            .output()
            .expect("failed to execute cargo test");
        assert!(
            test.status.success(),
            "Generated C++ project failed cargo test:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&test.stdout),
            String::from_utf8_lossy(&test.stderr)
        );

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn test_idiomatic_web_generation_outputs_axum_and_cargo_deps() {
        let out_dir = unique_temp_dir("idiomatic_web_out");

        let ir = CodebaseIR {
            project_name: "ExpressApi".into(),
            root_path: out_dir.to_string_lossy().to_string(),
            primary_language: SourceLanguage::TypeScript,
            project_kind: ProjectKind::WebService,
            detected_frameworks: vec!["express".into()],
            language_breakdown: BTreeMap::from([("typescript".into(), 1)]),
            modules: vec![],
            assets: vec![],
            dependencies: vec![],
            routes: vec![RouteIR {
                method: "GET".into(),
                path: "/api/users/:id".into(),
                handler_name: "getUser".into(),
                source_file: "server.ts".into(),
                response_kind: ResponseKind::Json,
                template_or_asset: None,
                body_lines: vec![],
            }],
            total_files: 1,
            total_lines: 10,
        };

        let plan = ArchitecturePlan {
            rust_project_name: "express_api".into(),
            layout: WorkspaceLayout::SingleLibraryAndBinary,
            async_runtime: true,
            has_web_server: true,
            web_framework: "axum".into(),
            error_strategy: "thiserror".into(),
            concurrency_strategy: "tokio".into(),
            architecture_rationale: vec![],
            crate_mappings: vec![CrateMapping {
                source_dependency: "express".into(),
                rust_crate: "axum".into(),
                version: "0.7".into(),
                features: vec![],
                rationale: "Idiomatic async Rust HTTP server".into(),
            }],
            module_mappings: vec![],
            preserved_assets: vec![],
            route_count: 1,
            symbol_count: 0,
        };

        let config = CodegenConfig::default(); // Idiomatic
        let report = generate_rust_project(&ir, &plan, &out_dir, &config).unwrap();
        assert_eq!(report.routes_generated, 1);

        let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
        assert!(cargo_toml.contains("axum = \"0.7\""));
        assert!(cargo_toml.contains("tower-http"));
        assert!(cargo_toml.contains("thiserror"));

        let routes_rs = fs::read_to_string(out_dir.join("src/routes.rs")).unwrap();
        assert!(routes_rs.contains(".route(\"/api/users/:id\", get(get_user))"));
        assert!(routes_rs.contains("ServeDir::new(\"assets\")"));

        let _ = fs::remove_dir_all(&out_dir);
    }
}
