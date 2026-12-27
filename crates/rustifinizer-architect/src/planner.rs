use crate::mapping::{
    build_crate_mappings, is_cli_dependency, is_network_or_async_dependency, is_web_dependency,
};
use rustifinizer_core::{
    to_snake_case, ArchitecturePlan, CodebaseIR, ModuleIR, ModuleMapping, ProjectKind,
    SourceLanguage, WorkspaceLayout,
};
use std::collections::BTreeSet;

/// Analyze a `CodebaseIR` and synthesize an idiomatic Rust `ArchitecturePlan`.
pub fn plan_architecture(ir: &CodebaseIR) -> ArchitecturePlan {
    let rust_project_name = to_snake_case(&ir.project_name);

    let has_web_server = detect_web_server(ir);
    let async_runtime = detect_async_runtime(ir, has_web_server);
    let has_cli = detect_cli(ir);
    let layout = choose_workspace_layout(ir, &rust_project_name, has_web_server, has_cli);

    let web_framework = if has_web_server {
        "axum".to_string()
    } else {
        "none".to_string()
    };

    let error_strategy = "thiserror (domain) + anyhow (application)".to_string();
    let concurrency_strategy = if async_runtime {
        "tokio async tasks + Arc<RwLock<T>>".to_string()
    } else {
        "rayon data-parallelism + std::sync".to_string()
    };

    let crate_mappings = build_crate_mappings(ir, has_web_server, async_runtime);
    let module_mappings = build_module_mappings(ir, &rust_project_name, &layout);

    let preserved_assets: Vec<String> = ir
        .assets
        .iter()
        .map(|a| a.relative_path.clone())
        .collect();

    let symbol_count: usize = module_mappings
        .iter()
        .map(|m| m.symbols_mapped.len())
        .sum();

    let route_count = if !ir.routes.is_empty() {
        ir.routes.len()
    } else {
        ir.modules.iter().map(|m| m.routes.len()).sum()
    };

    let architecture_rationale = build_rationale(
        ir,
        &layout,
        has_web_server,
        async_runtime,
        &web_framework,
        &error_strategy,
        &concurrency_strategy,
        module_mappings.len(),
        symbol_count,
        route_count,
        preserved_assets.len(),
    );

    ArchitecturePlan {
        rust_project_name,
        layout,
        async_runtime,
        has_web_server,
        web_framework,
        error_strategy,
        concurrency_strategy,
        architecture_rationale,
        crate_mappings,
        module_mappings,
        preserved_assets,
        route_count,
        symbol_count,
    }
}

fn detect_web_server(ir: &CodebaseIR) -> bool {
    if !ir.routes.is_empty()
        || matches!(
            ir.project_kind,
            ProjectKind::WebService | ProjectKind::FullstackWebsite
        )
        || ir.modules.iter().any(|m| !m.routes.is_empty())
    {
        return true;
    }

    if ir.detected_frameworks.iter().any(|f| is_web_dependency(f)) {
        return true;
    }

    if ir.dependencies.iter().any(|d| is_web_dependency(&d.name)) {
        return true;
    }

    ir.modules
        .iter()
        .any(|m| m.imports.iter().any(|i| is_web_dependency(i)))
}

fn detect_async_runtime(ir: &CodebaseIR, has_web_server: bool) -> bool {
    if has_web_server {
        return true;
    }

    let has_async_fn = ir.modules.iter().any(|m| {
        m.functions.iter().any(|f| f.is_async)
            || m.structs
                .iter()
                .any(|s| s.methods.iter().any(|meth| meth.is_async))
    });
    if has_async_fn {
        return true;
    }

    if ir
        .detected_frameworks
        .iter()
        .any(|f| is_network_or_async_dependency(f))
    {
        return true;
    }

    if ir
        .dependencies
        .iter()
        .any(|d| is_network_or_async_dependency(&d.name))
    {
        return true;
    }

    ir.modules
        .iter()
        .any(|m| m.imports.iter().any(|i| is_network_or_async_dependency(i)))
}

fn detect_cli(ir: &CodebaseIR) -> bool {
    if ir.project_kind == ProjectKind::CliApplication {
        return true;
    }
    ir.dependencies.iter().any(|d| is_cli_dependency(&d.name))
        || ir.detected_frameworks.iter().any(|f| is_cli_dependency(f))
        || ir
            .modules
            .iter()
            .any(|m| m.imports.iter().any(|i| is_cli_dependency(i)))
}

fn is_web_module(module: &ModuleIR) -> bool {
    if !module.routes.is_empty() {
        return true;
    }
    if module.imports.iter().any(|i| is_web_dependency(i)) {
        return true;
    }
    let lower_path = module.relative_path.to_ascii_lowercase();
    let lower_name = module.module_name.to_ascii_lowercase();
    const WEB_HINTS: &[&str] = &[
        "route",
        "router",
        "handler",
        "controller",
        "endpoint",
        "api",
        "web",
        "server",
        "view",
        "middleware",
    ];
    WEB_HINTS
        .iter()
        .any(|hint| lower_name.contains(hint) || lower_path.contains(hint))
}

fn choose_workspace_layout(
    ir: &CodebaseIR,
    rust_project_name: &str,
    has_web_server: bool,
    has_cli: bool,
) -> WorkspaceLayout {
    let module_count = ir.modules.len();

    let web_module_count = ir.modules.iter().filter(|m| is_web_module(m)).count();
    let core_module_count = module_count.saturating_sub(web_module_count);
    let has_distinct_web_and_core =
        has_web_server && web_module_count > 0 && core_module_count > 0;

    if module_count >= 6 && has_distinct_web_and_core {
        let mut crates = vec![
            format!("{}-core", rust_project_name),
            format!("{}-web", rust_project_name),
        ];
        if has_cli {
            crates.push(format!("{}-cli", rust_project_name));
        }
        return WorkspaceLayout::MultiCrateWorkspace { crates };
    }

    let has_entrypoint_or_routes =
        !ir.routes.is_empty() || ir.modules.iter().any(|m| m.is_entrypoint || !m.routes.is_empty());
    let has_library_modules = ir.modules.iter().any(|m| !m.is_entrypoint);

    if (has_entrypoint_or_routes && has_library_modules)
        || (ir.project_kind == ProjectKind::Library && module_count >= 1)
    {
        return WorkspaceLayout::SingleLibraryAndBinary;
    }

    WorkspaceLayout::SingleBinaryCrate
}

fn build_module_mappings(
    ir: &CodebaseIR,
    rust_project_name: &str,
    layout: &WorkspaceLayout,
) -> Vec<ModuleMapping> {
    let mut used_names: BTreeSet<(String, String)> = BTreeSet::new();
    let mut mappings = Vec::with_capacity(ir.modules.len());

    let cli_crate_name = match layout {
        WorkspaceLayout::MultiCrateWorkspace { crates } => crates
            .iter()
            .find(|c| c.ends_with("-cli"))
            .cloned(),
        _ => None,
    };

    for module in &ir.modules {
        let target_crate = match layout {
            WorkspaceLayout::SingleBinaryCrate | WorkspaceLayout::SingleLibraryAndBinary => {
                rust_project_name.to_string()
            }
            WorkspaceLayout::MultiCrateWorkspace { .. } => {
                if is_web_module(module) {
                    format!("{}-web", rust_project_name)
                } else if module.is_entrypoint {
                    if let Some(ref cli) = cli_crate_name {
                        cli.clone()
                    } else {
                        format!("{}-web", rust_project_name)
                    }
                } else {
                    format!("{}-core", rust_project_name)
                }
            }
        };

        let rust_module_name =
            deduplicated_module_name(module, &target_crate, &mut used_names);

        let target_rust_path = match layout {
            WorkspaceLayout::SingleBinaryCrate | WorkspaceLayout::SingleLibraryAndBinary => {
                format!("src/{}.rs", rust_module_name)
            }
            WorkspaceLayout::MultiCrateWorkspace { .. } => {
                format!("crates/{}/src/{}.rs", target_crate, rust_module_name)
            }
        };

        let mut symbols_mapped = Vec::new();
        for s in &module.structs {
            symbols_mapped.push(s.name.clone());
            for method in &s.methods {
                symbols_mapped.push(format!("{}::{}", s.name, method.name));
            }
        }
        for f in &module.functions {
            symbols_mapped.push(f.name.clone());
        }
        for c in &module.constants {
            symbols_mapped.push(c.name.clone());
        }

        let routes_mapped: Vec<String> = module
            .routes
            .iter()
            .map(|r| format!("{} {}", r.method.to_ascii_uppercase(), r.path))
            .collect();

        let mut notes = Vec::new();
        notes.push(format!(
            "Ported from {} ({} lines)",
            module.language.as_str(),
            module.line_count
        ));
        if module.is_entrypoint {
            notes.push("Application entrypoint wired into binary bootstrap".to_string());
        }
        if !module.structs.is_empty() {
            notes.push(format!(
                "Defines {} domain type(s) with serde Serialize/Deserialize",
                module.structs.len()
            ));
        }
        if !module.routes.is_empty() {
            notes.push(format!(
                "Exposes {} Axum HTTP route handler(s)",
                module.routes.len()
            ));
        }
        let has_async = module.functions.iter().any(|f| f.is_async)
            || module
                .structs
                .iter()
                .any(|s| s.methods.iter().any(|m| m.is_async));
        if has_async {
            notes.push("Uses async/await on Tokio runtime".to_string());
        }
        if matches!(layout, WorkspaceLayout::MultiCrateWorkspace { .. }) {
            if target_crate.ends_with("-web") {
                notes.push("Assigned to web/HTTP transport crate".to_string());
            } else if target_crate.ends_with("-cli") {
                notes.push("Assigned to CLI interface crate".to_string());
            } else {
                notes.push("Assigned to core domain logic crate".to_string());
            }
        }

        mappings.push(ModuleMapping {
            source_path: module.relative_path.clone(),
            target_rust_path,
            rust_module_name,
            target_crate,
            symbols_mapped,
            routes_mapped,
            notes,
        });
    }

    mappings
}

fn deduplicated_module_name(
    module: &ModuleIR,
    target_crate: &str,
    used_names: &mut BTreeSet<(String, String)>,
) -> String {
    let raw_stem = if !module.module_name.trim().is_empty() {
        module.module_name.as_str()
    } else {
        file_stem_from_path(&module.relative_path)
    };

    let mut base = to_snake_case(raw_stem);
    if base == "lib" {
        base = "lib_mod".to_string();
    }

    if used_names.insert((target_crate.to_string(), base.clone())) {
        return base;
    }

    // Try disambiguating with parent directory segment(s) from relative_path
    let normalized_path = module.relative_path.replace('\\', "/");
    let parts: Vec<&str> = normalized_path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.len() >= 2 {
        let parent = to_snake_case(parts[parts.len() - 2]);
        let candidate = format!("{}_{}", parent, base);
        if used_names.insert((target_crate.to_string(), candidate.clone())) {
            return candidate;
        }
    }

    // Fallback numeric suffix
    let mut idx = 2usize;
    loop {
        let candidate = format!("{}_{}", base, idx);
        if used_names.insert((target_crate.to_string(), candidate.clone())) {
            return candidate;
        }
        idx += 1;
    }
}

fn file_stem_from_path(path: &str) -> &str {
    let normalized = path.rsplit(&['/', '\\'][..]).next().unwrap_or(path);
    normalized
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(normalized)
}

#[allow(clippy::too_many_arguments)]
fn build_rationale(
    ir: &CodebaseIR,
    layout: &WorkspaceLayout,
    has_web_server: bool,
    async_runtime: bool,
    web_framework: &str,
    error_strategy: &str,
    concurrency_strategy: &str,
    module_count: usize,
    symbol_count: usize,
    route_count: usize,
    asset_count: usize,
) -> Vec<String> {
    let mut bullets = Vec::new();

    match layout {
        WorkspaceLayout::MultiCrateWorkspace { crates } => {
            bullets.push(format!(
                "Multi-crate Cargo workspace ({}) cleanly separates domain logic from HTTP/transport boundaries across {} modules, improving incremental compilation and dependency hygiene.",
                crates.join(", "),
                module_count
            ));
        }
        WorkspaceLayout::SingleLibraryAndBinary => {
            bullets.push(format!(
                "Single library + binary crate layout exposes reusable domain modules via `lib.rs` while keeping binary startup thin in `main.rs` across {} modules.",
                module_count
            ));
        }
        WorkspaceLayout::SingleBinaryCrate => {
            bullets.push(format!(
                "Single binary crate layout minimizes boilerplate for this compact {} module application while remaining ready to split into a library as it grows.",
                module_count
            ));
        }
    }

    let lang_benefit = match ir.primary_language {
        SourceLanguage::Python => {
            "Eliminates Python GIL contention, interpreter overhead, and dynamic typing runtime errors with zero-cost static typing and native compilation."
        }
        SourceLanguage::Cpp | SourceLanguage::C => {
            "Replaces manual memory management, raw pointers, and undefined behavior with Rust's borrow checker, RAII ownership, and thread-safe concurrency guarantees."
        }
        SourceLanguage::TypeScript | SourceLanguage::JavaScript => {
            "Replaces single-threaded event-loop and runtime coercion overhead with predictable native performance, strict static types, and minimal memory footprint."
        }
        _ => {
            "Provides memory safety without garbage collection, strict compile-time invariants, and predictable low-latency native execution."
        }
    };
    bullets.push(lang_benefit.to_string());

    if async_runtime {
        bullets.push(format!(
            "Adopts `{}` to handle concurrent network I/O and asynchronous workflows with low-overhead cooperative multitasking.",
            concurrency_strategy
        ));
    } else {
        bullets.push(format!(
            "Adopts `{}` for deterministic, data-race-free CPU parallelism without async runtime overhead.",
            concurrency_strategy
        ));
    }

    if has_web_server {
        bullets.push(format!(
            "Uses `{}` with Tower middleware to deliver 1-to-1 HTTP parity for all {} discovered route(s){}.",
            web_framework,
            route_count,
            if asset_count > 0 {
                format!(" and serves {} preserved static asset(s)", asset_count)
            } else {
                String::new()
            }
        ));
    }

    bullets.push(format!(
        "Standardizes error handling on `{}` so domain modules return structured typed errors while binary entrypoints attach rich context.",
        error_strategy
    ));

    bullets.push(format!(
        "Maintains strict 1-to-1 traceability: {} source module(s) mapped to Rust files covering {} symbol(s){}.",
        module_count,
        symbol_count,
        if asset_count > 0 {
            format!(" with {} static asset(s) preserved verbatim", asset_count)
        } else {
            String::new()
        }
    ));

    bullets
}
