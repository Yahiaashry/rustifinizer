---
name: rustifinizer
description: >-
  Analyze any codebase and turn it into Rust with the best architecture possible
  for the one-to-one functionalities of the project. Supports Python, C/C++,
  JavaScript/TypeScript, Go, and fullstack websites, preserving routes and
  static assets while verifying compilation, tests, and route/symbol parity via
  the rustifinizer CLI or Web Dashboard.
---

# Rustifinizer

**Core goal:** Analyze any codebase and turn it into Rust with the best
architecture possible for the one-to-one functionalities of the project.

Use this skill to inspect a source repository, design the optimal idiomatic
Rust architecture, generate a compiling 1-to-1 Rust equivalent (preserving web
routes, APIs, and static website assets), and verify parity automatically.

---

## Prerequisites

Ensure the `rustifinizer` binary is built from the repository root:

```bash
cargo build --release -p rustifinizer-cli
```

- Binary path: `target/release/rustifinizer` (or `target\release\rustifinizer.exe` on Windows).
- Alternatively, invoke via `cargo run -p rustifinizer-cli -- <subcommand>`.
- **Windows MSVC note**: Ensure `link.exe` is on `PATH` (e.g., via VS Developer Command Prompt or `vcvars64.bat`).

---

## End-to-End Conversion Workflow

Follow these steps in order when porting a codebase to Rust:

### 1. Analyze the Source Codebase

Inspect languages, frameworks, modules, structs/classes, functions, HTTP routes,
dependencies, and static website assets:

```bash
rustifinizer analyze <source_path>
# Machine-readable IR:
rustifinizer analyze <source_path> --json
```

Confirm:
- Primary language and detected frameworks (`flask`, `fastapi`, `express`, `cmake`, etc.).
- Every HTTP route and static asset (`templates/`, `static/`, `public/`) is discovered.

### 2. Design the Idiomatic Rust Architecture

Generate the architectural blueprint (`ARCHITECTURE.md`) with workspace layout,
dependency-to-crate mappings, concurrency/error strategies, Mermaid diagram, and
1-to-1 file traceability:

```bash
rustifinizer plan <source_path> --out ARCHITECTURE.md
# Machine-readable plan:
rustifinizer plan <source_path> --json
```

Review the plan before converting:
- **Layout**: `SingleBinaryCrate`, `SingleLibraryAndBinary`, or `MultiCrateWorkspace`.
- **Crate mappings**: e.g., Flask/FastAPI/Express -> `axum` + `tokio` + `tower-http` + `serde`; `requests`/`axios`/`curl` -> `reqwest`; `argparse`/`click`/`commander` -> `clap`; `sqlalchemy`/`prisma` -> `sqlx`; `logging`/`spdlog`/`pino` -> `tracing`.

### 3. Choose the Target Runtime and Convert 1-to-1

Select the runtime mode based on the goal:

| Runtime | Flag | When to Use |
| --- | --- | --- |
| **Idiomatic** *(default)* | `--runtime idiomatic` | Production Rust architecture targeting `axum`, `tokio`, `serde`, `tower-http` (`ServeDir`), `tracing`, and `thiserror`. |
| **Standalone** | `--runtime standalone` | Zero-dependency Rust `std` output (including a multi-threaded HTTP/1.1 + static asset server) that compiles and runs offline immediately. |

Run the conversion (add `--verify` to immediately run `cargo check`, `cargo test`, and parity audits):

```bash
# Offline-verifiable standalone Rust project:
rustifinizer convert <source_path> -o <output_path> --runtime standalone --verify

# Idiomatic Axum/Tokio production Rust project:
rustifinizer convert <source_path> -o <output_path> --runtime idiomatic
```

Useful flags:
- `--no-assets` — skip copying static website assets into `assets/`.
- `--no-tests` — skip generating `tests/parity_tests.rs`.
- `--llm-endpoint <url> --llm-model <model>` — configure optional LLM refinement hook.

### 4. Verify Compilation & 1-to-1 Parity

Run `verify` at any point after manual or agent-assisted refinements to ensure
100% parity is maintained:

```bash
rustifinizer verify <source_path> <output_path>
rustifinizer verify <source_path> <output_path> --json
```

Check that all four metrics pass:
- `cargo check`: **PASS**
- `cargo test`: **PASS**
- `Route Parity`: **100.0%** (every source HTTP route mapped)
- `Symbol Parity`: **100.0%** (every source struct/class and function mapped)

### 5. Refine Complex Logic (When Needed)

Inspect generated files in `<output_path>/src/` and `<output_path>/MIGRATION_MAP.md`:
1. Look for any functions where complex dynamic language idioms fell back to safe stubs with original source lines preserved in comments.
2. Replace those stub bodies with idiomatic Rust implementations while preserving exact function signatures, HTTP route paths, status codes, and response shapes.
3. Re-run `rustifinizer verify <source_path> <output_path>` until `cargo check`, `cargo test`, route parity, and symbol parity all pass with zero warnings.

### 6. Interactive Web Dashboard (Optional)

Launch the built-in dark-mode Web UI to visually inspect the architecture,
1-to-1 module/route tables, generated Rust files, and verification badges:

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

---

## Bundled Examples for Quick Verification

Test the full pipeline against the repository's sample projects:

```bash
# Python Flask fullstack website
rustifinizer convert ./examples/python-webapp -o ./out/python-webapp-rs --runtime standalone --verify

# C++17 vector math engine
rustifinizer convert ./examples/cpp-engine -o ./out/cpp-engine-rs --runtime standalone --verify

# Node.js Express API
rustifinizer convert ./examples/js-express-api -o ./out/js-express-api-rs --runtime standalone --verify
```
