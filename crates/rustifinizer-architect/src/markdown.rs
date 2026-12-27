use rustifinizer_core::{ArchitecturePlan, CodebaseIR, RouteIR, WorkspaceLayout};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Render a comprehensive, human-readable `ARCHITECTURE.md` blueprint from the IR and plan.
pub fn render_architecture_markdown(ir: &CodebaseIR, plan: &ArchitecturePlan) -> String {
    let mut out = String::with_capacity(4096);

    // Header
    let _ = writeln!(out, "# Rust Architecture Blueprint: `{}`\n", plan.rust_project_name);

    // 1. Executive Summary
    let _ = writeln!(out, "## Executive Summary\n");
    let frameworks = if ir.detected_frameworks.is_empty() {
        "None detected".to_string()
    } else {
        ir.detected_frameworks.join(", ")
    };
    let _ = writeln!(out, "| Metric | Value |");
    let _ = writeln!(out, "| --- | --- |");
    let _ = writeln!(out, "| Source Project | `{}` |", escape_md(&ir.project_name));
    let _ = writeln!(out, "| Target Rust Package | `{}` |", escape_md(&plan.rust_project_name));
    let _ = writeln!(out, "| Primary Source Language | `{}` |", ir.primary_language.as_str());
    let _ = writeln!(out, "| Project Kind | `{}` |", ir.project_kind.as_str());
    let _ = writeln!(out, "| Detected Frameworks | {} |", escape_md(&frameworks));
    let _ = writeln!(out, "| Source Files / Lines | {} files / {} lines |", ir.total_files, ir.total_lines);
    let _ = writeln!(out, "| Mapped Rust Modules | {} |", plan.module_mappings.len());
    let _ = writeln!(out, "| Mapped Symbols | {} |", plan.symbol_count);
    let _ = writeln!(out, "| HTTP Routes | {} |", plan.route_count);
    let _ = writeln!(out, "| Preserved Static Assets | {} |", plan.preserved_assets.len());
    let _ = writeln!(out);

    // 2. Recommended Rust Architecture & Rationale
    let _ = writeln!(out, "## Recommended Rust Architecture & Rationale\n");
    let layout_desc = match &plan.layout {
        WorkspaceLayout::SingleBinaryCrate => "`SingleBinaryCrate` (`src/main.rs`)".to_string(),
        WorkspaceLayout::SingleLibraryAndBinary => {
            "`SingleLibraryAndBinary` (`src/lib.rs` + `src/main.rs`)".to_string()
        }
        WorkspaceLayout::MultiCrateWorkspace { crates } => {
            format!("`MultiCrateWorkspace` (`{}`)", crates.join("`, `"))
        }
    };
    let _ = writeln!(out, "- **Workspace Layout**: {}", layout_desc);
    let _ = writeln!(
        out,
        "- **Async Runtime**: {}",
        if plan.async_runtime {
            "Enabled (`tokio`)"
        } else {
            "Not required (synchronous / data-parallel)"
        }
    );
    let _ = writeln!(
        out,
        "- **Web Server / Framework**: {}",
        if plan.has_web_server {
            format!("`{}`", plan.web_framework)
        } else {
            "`none`".to_string()
        }
    );
    let _ = writeln!(out, "- **Error Handling Strategy**: {}", plan.error_strategy);
    let _ = writeln!(out, "- **Concurrency Strategy**: {}\n", plan.concurrency_strategy);

    if !plan.architecture_rationale.is_empty() {
        let _ = writeln!(out, "### Architectural Rationale\n");
        for bullet in &plan.architecture_rationale {
            let _ = writeln!(out, "- {}", bullet);
        }
        let _ = writeln!(out);
    }

    // 3. Mermaid Component Diagram
    let _ = writeln!(out, "## Component Architecture Diagram\n");
    let _ = writeln!(out, "```mermaid");
    render_mermaid_diagram(&mut out, plan);
    let _ = writeln!(out, "```\n");

    // 4. Dependency-to-Crate Mapping Table
    let _ = writeln!(out, "## Dependency-to-Crate Mapping\n");
    if plan.crate_mappings.is_empty() {
        let _ = writeln!(out, "_No external dependencies mapped._\n");
    } else {
        let _ = writeln!(
            out,
            "| Source Dependency | Rust Crate | Version | Features | Rationale |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- |");
        for cm in &plan.crate_mappings {
            let features = if cm.features.is_empty() {
                "-".to_string()
            } else {
                format!("`{}`", cm.features.join(", "))
            };
            let _ = writeln!(
                out,
                "| `{}` | `{}` | `{}` | {} | {} |",
                escape_md(&cm.source_dependency),
                escape_md(&cm.rust_crate),
                escape_md(&cm.version),
                features,
                escape_md(&cm.rationale),
            );
        }
        let _ = writeln!(out);
    }

    // 5. 1-to-1 File & Symbol Traceability Table
    let _ = writeln!(out, "## 1-to-1 File & Symbol Traceability\n");
    if plan.module_mappings.is_empty() {
        let _ = writeln!(out, "_No source modules discovered._\n");
    } else {
        let _ = writeln!(
            out,
            "| Source File | Target Rust File | Crate | Mapped Symbols | Routes | Notes |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
        for mm in &plan.module_mappings {
            let symbols = if mm.symbols_mapped.is_empty() {
                "-".to_string()
            } else {
                mm.symbols_mapped
                    .iter()
                    .map(|s| format!("`{}`", escape_md(s)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let routes = if mm.routes_mapped.is_empty() {
                "-".to_string()
            } else {
                mm.routes_mapped
                    .iter()
                    .map(|r| format!("`{}`", escape_md(r)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let notes = if mm.notes.is_empty() {
                "-".to_string()
            } else {
                escape_md(&mm.notes.join("; "))
            };
            let _ = writeln!(
                out,
                "| `{}` | `{}` | `{}` | {} | {} | {} |",
                escape_md(&mm.source_path),
                escape_md(&mm.target_rust_path),
                escape_md(&mm.target_crate),
                symbols,
                routes,
                notes,
            );
        }
        let _ = writeln!(out);
    }

    // 6. HTTP Route Parity Table (only if routes exist)
    let routes = collect_routes(ir);
    if !routes.is_empty() {
        let _ = writeln!(out, "## HTTP Route Parity\n");
        let _ = writeln!(
            out,
            "| Method | Path | Handler | Response Kind | Source File | Template / Asset |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
        for r in &routes {
            let asset = r
                .template_or_asset
                .as_deref()
                .map(|t| format!("`{}`", escape_md(t)))
                .unwrap_or_else(|| "-".to_string());
            let _ = writeln!(
                out,
                "| `{}` | `{}` | `{}` | `{}` | `{}` | {} |",
                escape_md(&r.method.to_ascii_uppercase()),
                escape_md(&r.path),
                escape_md(&r.handler_name),
                r.response_kind.as_str(),
                escape_md(&r.source_file),
                asset,
            );
        }
        let _ = writeln!(out);
    }

    // 7. Preserved Static Assets
    let _ = writeln!(out, "## Preserved Static Assets\n");
    if ir.assets.is_empty() && plan.preserved_assets.is_empty() {
        let _ = writeln!(out, "_No static assets detected._");
    } else if !ir.assets.is_empty() {
        let _ = writeln!(out, "| Asset Path | Kind | Size (bytes) |");
        let _ = writeln!(out, "| --- | --- | ---: |");
        for asset in &ir.assets {
            let _ = writeln!(
                out,
                "| `{}` | `{}` | {} |",
                escape_md(&asset.relative_path),
                escape_md(&asset.kind),
                asset.size_bytes,
            );
        }
    } else {
        for asset in &plan.preserved_assets {
            let _ = writeln!(out, "- `{}`", escape_md(asset));
        }
    }

    out
}

fn render_mermaid_diagram(out: &mut String, plan: &ArchitecturePlan) {
    let _ = writeln!(out, "flowchart TD");

    let entry_label = if plan.has_web_server {
        format!(
            "HTTP Client / {} Server",
            plan.web_framework.to_ascii_uppercase()
        )
    } else {
        format!("Binary Entrypoint ({})", plan.rust_project_name)
    };
    let _ = writeln!(out, "    entry[\"{}\"]", escape_mermaid(&entry_label));

    // Group modules by target crate
    let mut by_crate: BTreeMap<&str, Vec<(usize, &str, &str)>> = BTreeMap::new();
    for (idx, mm) in plan.module_mappings.iter().enumerate() {
        by_crate.entry(mm.target_crate.as_str()).or_default().push((
            idx,
            mm.rust_module_name.as_str(),
            mm.target_rust_path.as_str(),
        ));
    }

    if by_crate.is_empty() {
        let _ = writeln!(
            out,
            "    root_pkg[\"{}\"]",
            escape_mermaid(&plan.rust_project_name)
        );
        let _ = writeln!(out, "    entry --> root_pkg");
    } else {
        for (crate_idx, (crate_name, mods)) in by_crate.iter().enumerate() {
            let sg_id = format!("crate_{}", crate_idx);
            let _ = writeln!(
                out,
                "    subgraph {}[\"{}\"]",
                sg_id,
                escape_mermaid(crate_name)
            );
            for (mod_idx, mod_name, target_path) in mods {
                let node_id = format!("mod_{}", mod_idx);
                let label = format!("{} ({})", mod_name, target_path);
                let _ = writeln!(out, "        {}[\"{}\"]", node_id, escape_mermaid(&label));
            }
            let _ = writeln!(out, "    end");
            let _ = writeln!(out, "    entry --> {}", sg_id);
        }
    }

    if !plan.preserved_assets.is_empty() {
        let _ = writeln!(
            out,
            "    assets[\"Preserved Static Assets ({} files)\"]",
            plan.preserved_assets.len()
        );
        let _ = writeln!(out, "    entry --> assets");
    }

    if !plan.crate_mappings.is_empty() {
        let top_crates: Vec<&str> = plan
            .crate_mappings
            .iter()
            .map(|c| c.rust_crate.as_str())
            .take(6)
            .collect();
        let label = format!("Rust Ecosystem Crates: {}", top_crates.join(", "));
        let _ = writeln!(out, "    deps[\"{}\"]", escape_mermaid(&label));
        if by_crate.is_empty() {
            let _ = writeln!(out, "    root_pkg --> deps");
        } else {
            for crate_idx in 0..by_crate.len() {
                let _ = writeln!(out, "    crate_{} --> deps", crate_idx);
            }
        }
    }
}

fn collect_routes(ir: &CodebaseIR) -> Vec<&RouteIR> {
    if !ir.routes.is_empty() {
        ir.routes.iter().collect()
    } else {
        ir.modules.iter().flat_map(|m| m.routes.iter()).collect()
    }
}

fn escape_md(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'").replace('\n', " ")
}
