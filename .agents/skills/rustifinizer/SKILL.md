---
name: rustifinizer
description: >-
  Agentic Rust migration skill for analyzing any codebase (Python, C/C++,
  JavaScript/TypeScript, Go, or fullstack web apps), designing an idiomatic Rust
  architecture, scaffolding a compiling 1-to-1 project skeleton with the
  rustifinizer CLI, porting all business logic and routes into real idiomatic
  Rust, and verifying behavioral parity with zero remaining stubs.
---

# Rustifinizer

**Core goal:** Port an existing codebase into **idiomatic, production-quality
Rust** with 1-to-1 functional parity—combining the deterministic `rustifinizer`
CLI (analysis, architecture planning, scaffolding, asset copying, and parity
tracking) with LLM-driven semantic porting and behavioral verification.

## How the CLI and Agent Work Together

`rustifinizer` is **not** a magic deterministic transpiler. Its CLI handles the
mechanical, repeatable parts deterministically, and **you (the LLM agent)** do
the real engineering work of porting the logic:

| Stage | Owner | Responsibility |
| --- | --- | --- |
| **1. Analyze & Inventory** | `rustifinizer analyze` | Walk the repo, extract modules, structs/classes, functions, HTTP routes, dependencies, and static assets. |
| **2. Architecture Blueprint** | `rustifinizer plan` | Design workspace layout, crate mappings, concurrency/error strategies, and `ARCHITECTURE.md`. |
| **3. Compiling Scaffold** | `rustifinizer convert` | Emit `Cargo.toml`, module files, `MIGRATION_MAP.md`, copied static assets, and compiling stubs preserving original source lines in comments. |
| **4. Semantic Rust Port** | **LLM Agent (You)** | Replace every stub with real idiomatic Rust, fix inferred types/ownership/error handling, and wire real routes, status codes, and state. |
| **5. Behavioral Verification** | **LLM Agent + `rustifinizer verify --strict`** | Replace smoke tests with real behavioral parity tests and verify `cargo check`, `cargo clippy`, `cargo test`, 100% route/symbol parity, and **0 stubs remaining**. |

---

## Prerequisites (Optional CLI Acceleration)

If working inside the `rustifinizer` repository or with `rustifinizer` on `PATH`:

```bash
cargo build --release -p rustifinizer-cli
```

- Binary path: `target/release/rustifinizer` (or `target\release\rustifinizer.exe` on Windows).
- Alternatively invoke via `cargo run -p rustifinizer-cli -- <subcommand>`.
- **Windows MSVC note**: Ensure `link.exe` is on `PATH` (e.g., via VS Developer Command Prompt or `vcvars64.bat`).

**No-Binary Fallback:** If the `rustifinizer` binary is not installed or cannot
be built in the current environment, execute Steps 1–5 directly using your
standard file-reading, editing, and `cargo` tools while following the exact
same architecture, crate-mapping, and verification standards below.

---

## End-to-End Porting Workflow

Follow every step in order. **Never stop after Step 3**—a scaffold with stubs is
only the starting point, not a completed port.

### 1. Analyze the Source Codebase

Run the analyzer to get a deterministic inventory of languages, frameworks,
modules, structs/classes, functions, HTTP routes, dependencies, and assets:

```bash
rustifinizer analyze <source_path>
# Machine-readable IR:
rustifinizer analyze <source_path> --json
```

Read the actual source files as well—heuristic analyzers can miss dynamic
routes, middleware, decorators, macros, or implicit state. Confirm:
- Primary language(s) and frameworks (`flask`, `fastapi`, `express`, `cmake`, etc.).
- Every HTTP route, status code, request/response schema, and static asset (`templates/`, `static/`, `public/`).
- Persistence, config/env vars, background tasks, and error behavior.

### 2. Design the Idiomatic Rust Architecture

Generate the architectural blueprint (`ARCHITECTURE.md`):

```bash
rustifinizer plan <source_path> --out ARCHITECTURE.md
# Machine-readable plan:
rustifinizer plan <source_path> --json
```

Review and refine the architecture before writing code:
- **Layout**: `SingleBinaryCrate`, `SingleLibraryAndBinary`, or `MultiCrateWorkspace`.
- **Standard Crate Mappings**:
  - Flask / FastAPI / Express → `axum` + `tokio` + `tower-http` (`ServeDir`) + `serde` / `serde_json`
  - `requests` / `httpx` / `axios` / `curl` → `reqwest`
  - `argparse` / `click` / `commander` → `clap`
  - `sqlalchemy` / `prisma` / `psycopg2` → `sqlx`
  - `logging` / `spdlog` / `pino` → `tracing` + `tracing-subscriber`
  - Custom exceptions / error classes → `thiserror` (libraries) / `anyhow` (binaries)

### 3. Generate the Compiling Scaffold

Choose the target runtime mode:

| Runtime | Flag | When to Use |
| --- | --- | --- |
| **Idiomatic** *(default)* | `--runtime idiomatic` | Production Rust targeting `axum`, `tokio`, `serde`, `tower-http`, `tracing`, and `thiserror`. |
| **Standalone** | `--runtime standalone` | Zero-dependency Rust `std` output (including a multi-threaded HTTP/1.1 + static asset server) that compiles and runs completely offline. |

Generate the scaffold:

```bash
# Production idiomatic Rust scaffold:
rustifinizer convert <source_path> -o <output_path> --runtime idiomatic

# Zero-dependency offline scaffold:
rustifinizer convert <source_path> -o <output_path> --runtime standalone --verify
```

Useful flags:
- `--no-assets` — skip copying static website assets into `assets/`.
- `--no-tests` — skip generating starter `tests/parity_tests.rs`.

### 4. Port All Logic into Real Idiomatic Rust (Mandatory)

Inspect `<output_path>/MIGRATION_MAP.md` and every file under `<output_path>/src/`:

1. **Eliminate every stub**: Search for `// Original .* body preserved for manual/LLM refinement`, `todo!(`, and `unimplemented!(`. Implement the real logic for every single function, method, and HTTP handler by reading the original source file.
2. **Fix scaffolded types & signatures**: Replace overly literal or placeholder types (e.g., `HashMap<String, HashMap<String, String>>` or default `String` params) with real Rust types (`struct` + `#[derive(Serialize, Deserialize)]`, enums, `Option<T>`, `Result<T, AppError>`, `&str` / slices, `&mut self` where state mutates).
3. **Wire real state & HTTP semantics**:
   - Use proper shared state (`Arc<RwLock<...>>` / `axum::extract::State` / `std::sync::Mutex`) instead of disconnected stub handlers.
   - Preserve exact HTTP methods, paths, status codes (e.g. `201 Created`, `400 Bad Request`, `404 Not Found`), content types, and JSON payload shapes.
   - Serve preserved static assets and templates cleanly.
4. **Remove scaffold lint suppressions** (`#![allow(dead_code, unused_variables, ...)]`) once implementation is complete and fix real compiler/clippy warnings.

### 5. Write Behavioral Parity Tests & Run Strict Verification

Do **not** rely on the generated smoke tests (`let _ = my_fn();`) as proof of parity.

1. Upgrade `<output_path>/tests/parity_tests.rs` (and unit tests) to assert **actual behavior**:
   - Concrete inputs → expected outputs matching the original codebase.
   - Edge cases and error paths.
   - For web apps: real HTTP status codes, headers, JSON response fields, and stateful flows (e.g., `POST` creates an item that `GET` subsequently returns).
2. Run strict verification until everything passes:

```bash
cargo clippy --all-targets
rustifinizer verify <source_path> <output_path> --strict
```

A port is **complete** only when all five checks pass:
- `cargo check`: **PASS**
- `cargo clippy --all-targets`: **PASS** (no warnings)
- `cargo test`: **PASS** (with real behavioral assertions)
- `Route Parity` & `Symbol Parity`: **100.0%**
- `Stubs Left`: **0**

---

## Interactive Web Dashboard (Optional)

Launch the built-in dark-mode Web UI to visually inspect the codebase IR,
architecture blueprint, 1-to-1 mapping tables, generated scaffold files, and
remaining stub count:

```bash
rustifinizer serve --port 3737
```

REST API endpoints exposed by the dashboard:
- `GET /` — Interactive Web UI
- `GET /api/health` — Health check
- `GET /api/examples` — Bundled example projects
- `POST /api/analyze` — `{"path": "..."}`
- `POST /api/convert` — `{"source_path": "...", "output_path": "...", "runtime": "standalone"|"idiomatic", "verify": true}`
- `POST /api/file` — `{"path": "..."}`
