use rustifinizer_core::{CodebaseIR, CrateMapping};
use std::collections::BTreeSet;

/// Resolve a single normalized dependency/framework/import name to an idiomatic Rust crate mapping.
pub fn lookup_crate_mapping(dep_name: &str) -> Option<CrateMapping> {
    let raw = dep_name.trim();
    if raw.is_empty() {
        return None;
    }
    let normalized = normalize_dep_name(raw);
    let (rust_crate, version, features, rationale): (&str, &str, &[&str], &str) =
        match normalized.as_str() {
            // === Python ===
            "flask" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Idiomatic async HTTP web framework replacing Flask routing and view handlers",
            ),
            "fastapi" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Type-safe async HTTP API framework with extractor-based validation replacing FastAPI",
            ),
            "django" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Modular async web framework replacing Django views and URL routing",
            ),
            "uvicorn" => (
                "tokio",
                "1",
                &["full"],
                "High-performance async runtime and HTTP server foundation replacing Uvicorn",
            ),
            "requests" => (
                "reqwest",
                "0.12",
                &["json", "rustls-tls"],
                "Ergonomic async/blocking HTTP client replacing Python requests",
            ),
            "httpx" => (
                "reqwest",
                "0.12",
                &["json", "rustls-tls"],
                "Async HTTP client with connection pooling and TLS replacing httpx",
            ),
            "pydantic" => (
                "serde",
                "1",
                &["derive"],
                "Compile-time strongly-typed schema serialization and deserialization replacing Pydantic",
            ),
            "sqlalchemy" => (
                "sqlx",
                "0.8",
                &["runtime-tokio", "sqlite", "postgres", "macros"],
                "Compile-time checked async SQL toolkit replacing SQLAlchemy",
            ),
            "sqlite3" => (
                "rusqlite",
                "0.32",
                &["bundled"],
                "Safe idiomatic Rust SQLite bindings with bundled SQLite replacing sqlite3",
            ),
            "psycopg2" | "psycopg2-binary" | "psycopg" => (
                "sqlx",
                "0.8",
                &["runtime-tokio", "postgres"],
                "Async PostgreSQL driver and query builder replacing psycopg2",
            ),
            "redis" => (
                "redis",
                "0.27",
                &["tokio-comp"],
                "Native async Rust Redis client replacing Python redis",
            ),
            "celery" => (
                "apalis",
                "0.6",
                &["redis"],
                "Async background job processing and worker queues on Tokio replacing Celery",
            ),
            "click" => (
                "clap",
                "4",
                &["derive"],
                "Declarative derive-based CLI parser replacing Python click",
            ),
            "typer" => (
                "clap",
                "4",
                &["derive"],
                "Type-driven CLI argument parser replacing Python typer",
            ),
            "argparse" => (
                "clap",
                "4",
                &["derive"],
                "Compile-time verified CLI argument parser replacing argparse",
            ),
            "numpy" => (
                "ndarray",
                "0.16",
                &["rayon"],
                "N-dimensional numerical array library with data-parallelism replacing NumPy",
            ),
            "pandas" => (
                "polars",
                "0.43",
                &["lazy"],
                "High-performance multithreaded DataFrame engine replacing Pandas",
            ),
            "pytest" => (
                "rstest",
                "0.23",
                &[],
                "Fixture-based parameterized Rust unit testing with cargo test replacing pytest",
            ),
            "logging" => (
                "tracing",
                "0.1",
                &[],
                "Structured, async-aware diagnostics and logging replacing Python logging",
            ),

            // === C / C++ ===
            "cmake" => (
                "cargo",
                "1",
                &[],
                "Native Rust workspace and package build system replacing CMake",
            ),
            "pthread" | "pthreads" => (
                "rayon",
                "1.10",
                &[],
                "Fearless data-parallelism and safe thread pools replacing POSIX pthread",
            ),
            "boost" => (
                "itertools",
                "0.13",
                &[],
                "Idiomatic Rust stdlib plus itertools utilities replacing Boost libraries",
            ),
            "nlohmann_json" | "nlohmann-json" | "nlohmann/json" => (
                "serde_json",
                "1",
                &[],
                "Strongly-typed high-performance JSON serialization replacing nlohmann_json",
            ),
            "curl" | "libcurl" => (
                "reqwest",
                "0.12",
                &["json", "rustls-tls"],
                "Memory-safe pure-Rust HTTP client replacing libcurl",
            ),
            "spdlog" => (
                "tracing",
                "0.1",
                &[],
                "Structured high-throughput logging and spans replacing spdlog",
            ),
            "openssl" => (
                "rustls",
                "0.23",
                &[],
                "Memory-safe pure-Rust TLS stack replacing OpenSSL",
            ),
            "gtest" | "googletest" => (
                "rstest",
                "0.23",
                &[],
                "Native cargo test with rstest fixtures replacing GoogleTest",
            ),

            // === JS / TS ===
            "express" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Composable async HTTP router and Tower middleware replacing Express",
            ),
            "fastify" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "High-throughput async web framework replacing Fastify",
            ),
            "koa" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Tower-middleware-based async HTTP server replacing Koa",
            ),
            "next" | "nextjs" | "next.js" => (
                "axum",
                "0.7",
                &["macros", "json"],
                "Axum API and static asset server layer replacing Next.js server runtime",
            ),
            "axios" => (
                "reqwest",
                "0.12",
                &["json", "rustls-tls"],
                "Async HTTP client with JSON serialization replacing Axios",
            ),
            "node-fetch" | "node_fetch" => (
                "reqwest",
                "0.12",
                &["json", "rustls-tls"],
                "Ergonomic async HTTP client replacing node-fetch",
            ),
            "zod" => (
                "serde",
                "1",
                &["derive"],
                "Compile-time schema deserialization and validation replacing Zod",
            ),
            "prisma" | "@prisma/client" => (
                "sqlx",
                "0.8",
                &["runtime-tokio", "postgres", "sqlite", "macros"],
                "Type-safe async SQL queries replacing Prisma ORM",
            ),
            "mongoose" => (
                "mongodb",
                "3",
                &[],
                "Official async Rust MongoDB driver replacing Mongoose",
            ),
            "ws" => (
                "tokio-tungstenite",
                "0.24",
                &[],
                "Async WebSocket protocol implementation on Tokio replacing ws",
            ),
            "winston" => (
                "tracing",
                "0.1",
                &[],
                "Structured logging and subscriber pipeline replacing Winston",
            ),
            "pino" => (
                "tracing",
                "0.1",
                &[],
                "Low-overhead structured JSON logging replacing Pino",
            ),
            "commander" => (
                "clap",
                "4",
                &["derive"],
                "Declarative CLI argument parser replacing Commander",
            ),
            "yargs" => (
                "clap",
                "4",
                &["derive"],
                "Ergonomic CLI argument parser replacing Yargs",
            ),
            "jest" => (
                "rstest",
                "0.23",
                &[],
                "Native Rust unit testing with cargo test and rstest replacing Jest",
            ),
            "vitest" => (
                "rstest",
                "0.23",
                &[],
                "Fast native Rust unit testing with cargo test and rstest replacing Vitest",
            ),
            _ => return None,
        };

    Some(CrateMapping {
        source_dependency: raw.to_string(),
        rust_crate: rust_crate.to_string(),
        version: version.to_string(),
        features: features.iter().map(|f| (*f).to_string()).collect(),
        rationale: rationale.to_string(),
    })
}

/// Returns true if a dependency or framework indicates a web server.
pub fn is_web_dependency(name: &str) -> bool {
    matches!(
        normalize_dep_name(name).as_str(),
        "flask"
            | "fastapi"
            | "django"
            | "uvicorn"
            | "express"
            | "fastify"
            | "koa"
            | "next"
            | "nextjs"
            | "next.js"
            | "starlette"
            | "tornado"
            | "aiohttp"
    )
}

/// Returns true if a dependency or framework indicates network or async I/O.
pub fn is_network_or_async_dependency(name: &str) -> bool {
    if is_web_dependency(name) {
        return true;
    }
    matches!(
        normalize_dep_name(name).as_str(),
        "requests"
            | "httpx"
            | "axios"
            | "node-fetch"
            | "node_fetch"
            | "curl"
            | "libcurl"
            | "ws"
            | "redis"
            | "celery"
            | "sqlalchemy"
            | "psycopg2"
            | "psycopg2-binary"
            | "psycopg"
            | "prisma"
            | "@prisma/client"
            | "mongoose"
            | "asyncio"
            | "websockets"
            | "grpc"
    )
}

/// Returns true if a dependency or framework indicates a CLI application.
pub fn is_cli_dependency(name: &str) -> bool {
    matches!(
        normalize_dep_name(name).as_str(),
        "click" | "typer" | "argparse" | "commander" | "yargs"
    )
}

/// Build the complete deduplicated list of `CrateMapping`s for the analyzed codebase.
pub fn build_crate_mappings(
    ir: &CodebaseIR,
    has_web_server: bool,
    async_runtime: bool,
) -> Vec<CrateMapping> {
    let mut mappings = Vec::new();
    let mut seen_source_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut mapped_crates: BTreeSet<String> = BTreeSet::new();

    // 1. Explicit manifest dependencies
    for dep in &ir.dependencies {
        if let Some(m) = lookup_crate_mapping(&dep.name) {
            push_mapping(&mut mappings, &mut seen_source_pairs, &mut mapped_crates, m);
        }
    }

    // 2. Detected frameworks
    for fw in &ir.detected_frameworks {
        if let Some(m) = lookup_crate_mapping(fw) {
            push_mapping(&mut mappings, &mut seen_source_pairs, &mut mapped_crates, m);
        }
    }

    // 3. Imports inside modules (catches stdlib imports like sqlite3, argparse, logging, pthread, nlohmann/json)
    for module in &ir.modules {
        for imp in &module.imports {
            if let Some(m) = lookup_crate_mapping(imp) {
                push_mapping(&mut mappings, &mut seen_source_pairs, &mut mapped_crates, m);
            } else if let Some(root) = imp.split('.').next() {
                if let Some(m) = lookup_crate_mapping(root) {
                    push_mapping(&mut mappings, &mut seen_source_pairs, &mut mapped_crates, m);
                }
            }
        }
    }

    // 4. Baseline idiomatic crates for core architectural capabilities
    if has_web_server && !mapped_crates.contains("axum") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "http-server".to_string(),
                rust_crate: "axum".to_string(),
                version: "0.7".to_string(),
                features: vec!["macros".to_string(), "json".to_string()],
                rationale: "Idiomatic async HTTP web framework for route parity".to_string(),
            },
        );
    }

    if has_web_server && !ir.assets.is_empty() && !mapped_crates.contains("tower-http") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "static-assets".to_string(),
                rust_crate: "tower-http".to_string(),
                version: "0.6".to_string(),
                features: vec!["fs".to_string(), "trace".to_string(), "cors".to_string()],
                rationale: "Serves preserved static HTML/CSS/JS assets and HTTP middleware"
                    .to_string(),
            },
        );
    }

    if async_runtime && !mapped_crates.contains("tokio") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "async-runtime".to_string(),
                rust_crate: "tokio".to_string(),
                version: "1".to_string(),
                features: vec!["full".to_string()],
                rationale: "Multi-threaded async runtime for concurrent I/O and web serving"
                    .to_string(),
            },
        );
    }

    let has_structs = ir.modules.iter().any(|m| !m.structs.is_empty());
    if (has_structs || has_web_server) && !mapped_crates.contains("serde") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "serialization".to_string(),
                rust_crate: "serde".to_string(),
                version: "1".to_string(),
                features: vec!["derive".to_string()],
                rationale: "Zero-cost compile-time serialization for domain models and DTOs"
                    .to_string(),
            },
        );
    }

    if (has_structs || has_web_server) && !mapped_crates.contains("serde_json") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "json".to_string(),
                rust_crate: "serde_json".to_string(),
                version: "1".to_string(),
                features: vec![],
                rationale: "JSON encoding and decoding for API payloads and config".to_string(),
            },
        );
    }

    if !mapped_crates.contains("thiserror") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "domain-errors".to_string(),
                rust_crate: "thiserror".to_string(),
                version: "2".to_string(),
                features: vec![],
                rationale: "Ergonomic derive macros for strongly-typed domain error enums"
                    .to_string(),
            },
        );
    }

    if !mapped_crates.contains("anyhow") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "app-errors".to_string(),
                rust_crate: "anyhow".to_string(),
                version: "1".to_string(),
                features: vec![],
                rationale: "Contextual error propagation at application and binary boundaries"
                    .to_string(),
            },
        );
    }

    if !mapped_crates.contains("tracing") {
        push_mapping(
            &mut mappings,
            &mut seen_source_pairs,
            &mut mapped_crates,
            CrateMapping {
                source_dependency: "observability".to_string(),
                rust_crate: "tracing".to_string(),
                version: "0.1".to_string(),
                features: vec![],
                rationale: "Structured logging and diagnostic instrumentation".to_string(),
            },
        );
    }

    mappings
}

fn push_mapping(
    mappings: &mut Vec<CrateMapping>,
    seen_source_pairs: &mut BTreeSet<(String, String)>,
    mapped_crates: &mut BTreeSet<String>,
    mapping: CrateMapping,
) {
    let key = (
        normalize_dep_name(&mapping.source_dependency),
        mapping.rust_crate.clone(),
    );
    if seen_source_pairs.insert(key) {
        mapped_crates.insert(mapping.rust_crate.clone());
        mappings.push(mapping);
    }
}

/// Normalize dependency names from manifests/imports (strip version specifiers, angle brackets, extras).
pub fn normalize_dep_name(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches(|c| c == '<' || c == '>' || c == '"' || c == '\'');
    // Strip Python extras like `uvicorn[standard]` or version constraints like `flask>=2.0`
    let base = trimmed
        .split(&['[', '=', '>', '<', '!', '~', ';', ' '][..])
        .next()
        .unwrap_or(trimmed);
    let lower = base.to_ascii_lowercase();
    // Handle header suffixes like `nlohmann/json.hpp` or `sqlite3.h` or `pthread.h`
    lower
        .trim_end_matches(".hpp")
        .trim_end_matches(".hxx")
        .trim_end_matches(".h")
        .to_string()
}
