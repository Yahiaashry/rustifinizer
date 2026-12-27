mod mapping;
mod markdown;
mod planner;

pub use markdown::render_architecture_markdown;
pub use planner::plan_architecture;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapping::lookup_crate_mapping;
    use rustifinizer_core::{
        AssetFileIR, CodebaseIR, ConstantIR, DependencyIR, FieldIR, FunctionIR, ModuleIR, ParamIR,
        ProjectKind, ResponseKind, RouteIR, SourceLanguage, StructIR, WorkspaceLayout,
    };
    use std::collections::BTreeMap;

    fn make_fn(name: &str, is_async: bool) -> FunctionIR {
        FunctionIR {
            name: name.to_string(),
            params: vec![ParamIR {
                name: "arg".to_string(),
                source_type: Some("str".to_string()),
                default_value: None,
            }],
            return_type: Some("str".to_string()),
            is_async,
            is_public: true,
            body_lines: vec!["return arg".to_string()],
            doc: None,
            line_start: 1,
            line_end: 3,
        }
    }

    fn make_struct(name: &str, method_names: &[&str]) -> StructIR {
        StructIR {
            name: name.to_string(),
            fields: vec![FieldIR {
                name: "id".to_string(),
                source_type: Some("int".to_string()),
                default_value: None,
            }],
            methods: method_names
                .iter()
                .map(|m| make_fn(m, false))
                .collect(),
            base_types: vec![],
            doc: None,
            line_start: 1,
        }
    }

    fn make_module(
        relative_path: &str,
        module_name: &str,
        language: SourceLanguage,
        is_entrypoint: bool,
    ) -> ModuleIR {
        ModuleIR {
            relative_path: relative_path.to_string(),
            module_name: module_name.to_string(),
            language,
            line_count: 50,
            imports: vec![],
            structs: vec![],
            functions: vec![],
            constants: vec![],
            routes: vec![],
            is_entrypoint,
            raw_source: String::new(),
        }
    }

    fn make_route(method: &str, path: &str, handler: &str, source_file: &str) -> RouteIR {
        RouteIR {
            method: method.to_string(),
            path: path.to_string(),
            handler_name: handler.to_string(),
            source_file: source_file.to_string(),
            response_kind: ResponseKind::Json,
            template_or_asset: None,
            body_lines: vec![],
        }
    }

    fn base_ir(name: &str, lang: SourceLanguage, kind: ProjectKind) -> CodebaseIR {
        CodebaseIR {
            project_name: name.to_string(),
            root_path: "/workspace/sample".to_string(),
            primary_language: lang,
            project_kind: kind,
            detected_frameworks: vec![],
            language_breakdown: BTreeMap::new(),
            modules: vec![],
            assets: vec![],
            dependencies: vec![],
            routes: vec![],
            total_files: 1,
            total_lines: 50,
        }
    }

    #[test]
    fn small_single_entrypoint_chooses_single_binary_crate() {
        let mut ir = base_ir("TinyCLI", SourceLanguage::Python, ProjectKind::CliApplication);
        let mut m = make_module("cli.py", "cli", SourceLanguage::Python, true);
        m.functions.push(make_fn("main", false));
        m.imports.push("argparse".to_string());
        ir.modules.push(m);

        let plan = plan_architecture(&ir);
        assert_eq!(plan.rust_project_name, "tiny_cli");
        assert_eq!(plan.layout, WorkspaceLayout::SingleBinaryCrate);
        assert!(!plan.async_runtime);
        assert!(!plan.has_web_server);
        assert_eq!(plan.web_framework, "none");
        assert_eq!(plan.error_strategy, "thiserror (domain) + anyhow (application)");
        assert_eq!(
            plan.concurrency_strategy,
            "rayon data-parallelism + std::sync"
        );
        assert_eq!(plan.module_mappings.len(), 1);
        assert_eq!(plan.module_mappings[0].target_rust_path, "src/cli.rs");
        assert!(plan
            .crate_mappings
            .iter()
            .any(|c| c.rust_crate == "clap"));
    }

    #[test]
    fn entrypoint_plus_library_modules_chooses_single_library_and_binary() {
        let mut ir = base_ir("FlaskBlog", SourceLanguage::Python, ProjectKind::FullstackWebsite);
        ir.detected_frameworks.push("flask".to_string());
        ir.dependencies.push(DependencyIR {
            name: "flask".to_string(),
            version: Some("3.0.0".to_string()),
            ecosystem: "pypi".to_string(),
            source_manifest: "requirements.txt".to_string(),
        });

        let route = make_route("GET", "/posts", "list_posts", "app.py");
        let mut app = make_module("app.py", "app", SourceLanguage::Python, true);
        app.routes.push(route.clone());
        app.functions.push(make_fn("list_posts", false));

        let mut models = make_module("models.py", "models", SourceLanguage::Python, false);
        models.structs.push(make_struct("Post", &["summary"]));
        models.constants.push(ConstantIR {
            name: "MAX_POSTS".to_string(),
            source_type: Some("int".to_string()),
            value: "100".to_string(),
        });

        ir.routes.push(route);
        ir.modules.push(app);
        ir.modules.push(models);
        ir.assets.push(AssetFileIR {
            relative_path: "static/style.css".to_string(),
            kind: "css".to_string(),
            size_bytes: 512,
        });

        let plan = plan_architecture(&ir);
        assert_eq!(plan.layout, WorkspaceLayout::SingleLibraryAndBinary);
        assert!(plan.async_runtime);
        assert!(plan.has_web_server);
        assert_eq!(plan.web_framework, "axum");
        assert_eq!(
            plan.concurrency_strategy,
            "tokio async tasks + Arc<RwLock<T>>"
        );
        assert_eq!(plan.route_count, 1);
        assert_eq!(plan.symbol_count, 4); // list_posts, Post, Post::summary, MAX_POSTS
        assert_eq!(plan.preserved_assets, vec!["static/style.css"]);
        assert!(plan
            .crate_mappings
            .iter()
            .any(|c| c.rust_crate == "axum"));
        assert!(plan
            .crate_mappings
            .iter()
            .any(|c| c.rust_crate == "tower-http"));
    }

    #[test]
    fn six_plus_modules_with_web_and_core_chooses_multi_crate_workspace() {
        let mut ir = base_ir("MegaShop", SourceLanguage::TypeScript, ProjectKind::WebService);
        ir.detected_frameworks.push("express".to_string());
        ir.dependencies.push(DependencyIR {
            name: "express".to_string(),
            version: Some("4.19.0".to_string()),
            ecosystem: "npm".to_string(),
            source_manifest: "package.json".to_string(),
        });

        let r1 = make_route("GET", "/api/items", "get_items", "src/routes/items.ts");
        let r2 = make_route("POST", "/api/orders", "create_order", "src/routes/orders.ts");

        let mut m1 = make_module("src/routes/items.ts", "items", SourceLanguage::TypeScript, false);
        m1.routes.push(r1.clone());
        let mut m2 = make_module("src/routes/orders.ts", "orders", SourceLanguage::TypeScript, false);
        m2.routes.push(r2.clone());
        let m3 = make_module("src/models/item.ts", "item", SourceLanguage::TypeScript, false);
        let m4 = make_module("src/models/order.ts", "order", SourceLanguage::TypeScript, false);
        let m5 = make_module("src/db/pool.ts", "pool", SourceLanguage::TypeScript, false);
        let m6 = make_module("src/utils/money.ts", "money", SourceLanguage::TypeScript, false);

        ir.routes.extend([r1, r2]);
        ir.modules.extend([m1, m2, m3, m4, m5, m6]);

        let plan = plan_architecture(&ir);
        match &plan.layout {
            WorkspaceLayout::MultiCrateWorkspace { crates } => {
                assert!(crates.contains(&"mega_shop-core".to_string()));
                assert!(crates.contains(&"mega_shop-web".to_string()));
            }
            other => panic!("Expected MultiCrateWorkspace, got {:?}", other),
        }

        let items_map = plan
            .module_mappings
            .iter()
            .find(|m| m.source_path == "src/routes/items.ts")
            .unwrap();
        assert_eq!(items_map.target_crate, "mega_shop-web");
        assert_eq!(
            items_map.target_rust_path,
            "crates/mega_shop-web/src/items.rs"
        );

        let money_map = plan
            .module_mappings
            .iter()
            .find(|m| m.source_path == "src/utils/money.ts")
            .unwrap();
        assert_eq!(money_map.target_crate, "mega_shop-core");
        assert_eq!(
            money_map.target_rust_path,
            "crates/mega_shop-core/src/money.rs"
        );
    }

    #[test]
    fn deduplicates_colliding_module_names() {
        let mut ir = base_ir("DupMod", SourceLanguage::Python, ProjectKind::Library);
        let m1 = make_module("api/models.py", "models", SourceLanguage::Python, false);
        let m2 = make_module("db/models.py", "models", SourceLanguage::Python, false);
        let m3 = make_module("db/models_extra.py", "models", SourceLanguage::Python, false);
        ir.modules.extend([m1, m2, m3]);

        let plan = plan_architecture(&ir);
        let paths: Vec<&str> = plan
            .module_mappings
            .iter()
            .map(|m| m.target_rust_path.as_str())
            .collect();
        assert_eq!(paths.len(), 3);
        assert_eq!(paths[0], "src/models.rs");
        assert_eq!(paths[1], "src/db_models.rs");
        assert_eq!(paths[2], "src/models_2.rs");
    }

    #[test]
    fn all_required_python_cpp_jsts_dependencies_are_mapped() {
        let python_deps = [
            "flask",
            "fastapi",
            "django",
            "uvicorn",
            "requests",
            "httpx",
            "pydantic",
            "sqlalchemy",
            "sqlite3",
            "psycopg2",
            "redis",
            "celery",
            "click",
            "typer",
            "argparse",
            "numpy",
            "pandas",
            "pytest",
            "logging",
        ];
        let cpp_deps = [
            "cmake",
            "pthread",
            "boost",
            "nlohmann_json",
            "curl",
            "spdlog",
            "openssl",
            "sqlite3",
            "gtest",
        ];
        let js_ts_deps = [
            "express",
            "fastify",
            "koa",
            "next",
            "axios",
            "node-fetch",
            "zod",
            "prisma",
            "mongoose",
            "ws",
            "winston",
            "pino",
            "commander",
            "yargs",
            "jest",
            "vitest",
        ];

        for dep in python_deps
            .iter()
            .chain(cpp_deps.iter())
            .chain(js_ts_deps.iter())
        {
            let mapped = lookup_crate_mapping(dep);
            assert!(
                mapped.is_some(),
                "Expected dependency `{}` to have a Rust crate mapping",
                dep
            );
            let m = mapped.unwrap();
            assert!(!m.rust_crate.is_empty());
            assert!(!m.version.is_empty());
            assert!(!m.rationale.is_empty());
        }
    }

    #[test]
    fn async_function_enables_async_runtime_without_web_server() {
        let mut ir = base_ir("AsyncWorker", SourceLanguage::Python, ProjectKind::SystemsEngine);
        let mut m = make_module("worker.py", "worker", SourceLanguage::Python, true);
        m.functions.push(make_fn("process_batch", true));
        ir.modules.push(m);

        let plan = plan_architecture(&ir);
        assert!(plan.async_runtime);
        assert!(!plan.has_web_server);
        assert_eq!(plan.web_framework, "none");
        assert_eq!(
            plan.concurrency_strategy,
            "tokio async tasks + Arc<RwLock<T>>"
        );
    }

    #[test]
    fn render_architecture_markdown_contains_all_sections() {
        let mut ir = base_ir("DemoAPI", SourceLanguage::Python, ProjectKind::WebService);
        ir.detected_frameworks.push("fastapi".to_string());
        ir.dependencies.push(DependencyIR {
            name: "fastapi".to_string(),
            version: Some("0.111.0".to_string()),
            ecosystem: "pypi".to_string(),
            source_manifest: "requirements.txt".to_string(),
        });
        let route = RouteIR {
            method: "GET".to_string(),
            path: "/health".to_string(),
            handler_name: "health_check".to_string(),
            source_file: "main.py".to_string(),
            response_kind: ResponseKind::Json,
            template_or_asset: None,
            body_lines: vec![],
        };
        let mut m = make_module("main.py", "main", SourceLanguage::Python, true);
        m.functions.push(make_fn("health_check", true));
        m.routes.push(route.clone());
        ir.routes.push(route);
        ir.modules.push(m);
        ir.assets.push(AssetFileIR {
            relative_path: "templates/index.html".to_string(),
            kind: "html".to_string(),
            size_bytes: 1024,
        });

        let plan = plan_architecture(&ir);
        let md = render_architecture_markdown(&ir, &plan);

        assert!(md.contains("## Executive Summary"));
        assert!(md.contains("## Recommended Rust Architecture & Rationale"));
        assert!(md.contains("```mermaid"));
        assert!(md.contains("flowchart TD"));
        assert!(md.contains("## Dependency-to-Crate Mapping"));
        assert!(md.contains("## 1-to-1 File & Symbol Traceability"));
        assert!(md.contains("## HTTP Route Parity"));
        assert!(md.contains("/health"));
        assert!(md.contains("## Preserved Static Assets"));
        assert!(md.contains("templates/index.html"));
    }

    #[test]
    fn render_architecture_markdown_omits_route_table_when_no_routes() {
        let mut ir = base_ir("MathLib", SourceLanguage::Cpp, ProjectKind::Library);
        let mut m = make_module("src/vec.cpp", "vec", SourceLanguage::Cpp, false);
        m.structs.push(make_struct("Vec3", &["dot"]));
        ir.modules.push(m);

        let plan = plan_architecture(&ir);
        let md = render_architecture_markdown(&ir, &plan);

        assert!(md.contains("## Executive Summary"));
        assert!(!md.contains("## HTTP Route Parity"));
        assert!(md.contains("_No static assets detected._"));
    }

    #[test]
    fn handles_empty_codebase_ir_gracefully() {
        let ir = base_ir("EmptyApp", SourceLanguage::Unknown("text".into()), ProjectKind::Hybrid);
        let plan = plan_architecture(&ir);
        assert_eq!(plan.rust_project_name, "empty_app");
        assert_eq!(plan.layout, WorkspaceLayout::SingleBinaryCrate);
        assert!(plan.module_mappings.is_empty());
        assert_eq!(plan.route_count, 0);
        assert_eq!(plan.symbol_count, 0);

        let md = render_architecture_markdown(&ir, &plan);
        assert!(md.contains("## Executive Summary"));
        assert!(md.contains("_No source modules discovered._"));
        assert!(md.contains("```mermaid"));
    }

    #[test]
    fn cpp_project_with_network_deps_enables_async_and_maps_crates() {
        let mut ir = base_ir("NetEngine", SourceLanguage::Cpp, ProjectKind::SystemsEngine);
        for dep in ["cmake", "pthread", "nlohmann_json", "curl", "openssl", "spdlog", "gtest"] {
            ir.dependencies.push(DependencyIR {
                name: dep.to_string(),
                version: None,
                ecosystem: "cmake".to_string(),
                source_manifest: "CMakeLists.txt".to_string(),
            });
        }
        let mut m = make_module("src/client.cpp", "client", SourceLanguage::Cpp, true);
        m.functions.push(make_fn("fetch_data", false));
        ir.modules.push(m);

        let plan = plan_architecture(&ir);
        assert!(plan.async_runtime);
        assert!(!plan.has_web_server);
        assert_eq!(plan.web_framework, "none");

        let mapped: Vec<&str> = plan
            .crate_mappings
            .iter()
            .map(|c| c.rust_crate.as_str())
            .collect();
        for expected in ["cargo", "rayon", "serde_json", "reqwest", "rustls", "tracing", "rstest"] {
            assert!(
                mapped.contains(&expected),
                "Expected `{}` in crate_mappings: {:?}",
                expected,
                mapped
            );
        }
        assert!(plan
            .architecture_rationale
            .iter()
            .any(|b| b.contains("borrow checker")));
    }

    #[test]
    fn multi_crate_workspace_with_cli_adds_cli_crate_and_mermaid_subgraphs() {
        let mut ir = base_ir("FullPlatform", SourceLanguage::Python, ProjectKind::Hybrid);
        ir.detected_frameworks.push("fastapi".to_string());
        ir.dependencies.push(DependencyIR {
            name: "click".to_string(),
            version: Some("8.1".to_string()),
            ecosystem: "pypi".to_string(),
            source_manifest: "requirements.txt".to_string(),
        });

        let route = make_route("GET", "/status", "status", "web/routes.py");
        let mut m_web = make_module("web/routes.py", "routes", SourceLanguage::Python, false);
        m_web.routes.push(route.clone());
        ir.routes.push(route);

        let m_cli = make_module("cli.py", "cli", SourceLanguage::Python, true);
        let m_c1 = make_module("core/users.py", "users", SourceLanguage::Python, false);
        let m_c2 = make_module("core/billing.py", "billing", SourceLanguage::Python, false);
        let m_c3 = make_module("core/auth.py", "auth", SourceLanguage::Python, false);
        let m_c4 = make_module("core/db.py", "db", SourceLanguage::Python, false);

        ir.modules.extend([m_web, m_cli, m_c1, m_c2, m_c3, m_c4]);

        let plan = plan_architecture(&ir);
        match &plan.layout {
            WorkspaceLayout::MultiCrateWorkspace { crates } => {
                assert_eq!(
                    crates,
                    &vec![
                        "full_platform-core".to_string(),
                        "full_platform-web".to_string(),
                        "full_platform-cli".to_string(),
                    ]
                );
            }
            other => panic!("Expected MultiCrateWorkspace, got {:?}", other),
        }

        let cli_map = plan
            .module_mappings
            .iter()
            .find(|m| m.source_path == "cli.py")
            .unwrap();
        assert_eq!(cli_map.target_crate, "full_platform-cli");

        let md = render_architecture_markdown(&ir, &plan);
        assert!(md.contains("subgraph crate_0"));
        assert!(md.contains("full_platform-core"));
        assert!(md.contains("full_platform-web"));
        assert!(md.contains("full_platform-cli"));
    }
}
