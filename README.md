# Rustifinizer

**Analyze any codebase and turn it into Rust with the best architecture possible for the one-to-one functionalities of the project.**

Rustifinizer inspects existing projects (Python, C/C++, JavaScript/TypeScript, Go, HTML/CSS, and fullstack websites), extracts a language-agnostic Intermediate Representation (IR), designs the optimal idiomatic Rust workspace and crate blueprint (`ARCHITECTURE.md`), generates a complete 1-to-1 Rust project with full traceability (`MIGRATION_MAP.md`), preserves website routes and static assets, and verifies the generated project with `cargo check`, `cargo test`, and route/symbol parity checks — all via a zero-dependency CLI and an interactive Web Dashboard.

---

## Architecture

Rustifinizer is organized as a modular 7-crate Rust workspace with **zero third-party dependencies** in the toolchain itself:

```text
Source Codebase
      │
      ▼
rustifinizer-analyzer   ──► Extracts language-agnostic CodebaseIR (modules, structs,
      │                     functions, HTTP routes, dependencies, static assets)
      ▼
rustifinizer-architect  ──► Designs idiomatic Rust ArchitecturePlan (workspace layout,
      │                     crate mappings, 1-to-1 module mappings, ARCHITECTURE.md)
      ▼
rustifinizer-codegen    ──► Emits Cargo.toml, src/*.rs, HTTP router, preserved assets,
      │                     parity tests, and MIGRATION_MAP.md (Idiomatic or Standalone)
      ▼
rustifinizer-verifier   ──► Runs `cargo check`, `cargo test`, and 1-to-1 route & symbol
                            parity verification (VERIFICATION_REPORT.md)
```

| Crate | Responsibility |
| --- | --- |
| `rustifinizer-core` | Shared IR types (`CodebaseIR`, `ModuleIR`, `RouteIR`), `ArchitecturePlan`, `CodegenConfig`, `VerificationReport`, identifier normalization, and zero-dependency JSON engine. |
| `rustifinizer-analyzer` | Multi-language source walker & extractor for Python (Flask/FastAPI), C/C++ (CMake), JS/TS (Express/Node), Go, and web templates/assets. |
| `rustifinizer-architect` | Maps source ecosystems & dependencies to idiomatic Rust crates (`axum`, `tokio`, `serde`, `clap`, `thiserror`, `tracing`) and renders `ARCHITECTURE.md`. |
| `rustifinizer-codegen` | Generates compilable Rust projects in **Idiomatic** (`axum`/`tokio`/`serde`) or **Standalone** (zero-dependency offline stdlib) mode, plus optional LLM-assisted translation hooks. |
| `rustifinizer-verifier` | Executes `cargo check` and `cargo test` on generated projects and audits 1-to-1 route and symbol parity. |
| `rustifinizer-web` | Pure-stdlib HTTP server and embedded dark-mode interactive Web Dashboard (`rustifinizer serve`). |
| `rustifinizer-cli` | The `rustifinizer` command-line interface exposing `analyze`, `plan`, `convert`, `verify`, and `serve`. |

---

## Capabilities

- **Multi-Language Analysis**: Detects Python, C++, C, TypeScript, JavaScript, Go, HTML, CSS, SQL, and manifest dependencies (`requirements.txt`, `package.json`, `CMakeLists.txt`).
- **Two Target Runtimes**:
  - `idiomatic` *(default)*: Generates a modern Rust ecosystem layout targeting `axum`, `tokio`, `serde`, `thiserror`, and `tracing`.
  - `standalone`: Generates a zero-dependency Rust stdlib project that compiles and runs completely offline immediately.
- **1-to-1 Traceability**: Maps every source module, struct/class, function, and HTTP route to its Rust counterpart, preserving static assets (`templates/`, `static/`, `public/`).
- **Automated Parity Verification**: Verifies compilation (`cargo check`), generated parity tests (`cargo test`), route parity %, and symbol parity %.
- **Interactive Web Dashboard**: Browser-based UI with 1-click example demos, live architecture views, 1-to-1 mapping tables, generated code preview, and verification badges.

---

## Building

```bash
cargo build --release
```

The binary is produced at `target/release/rustifinizer` (or `target\release\rustifinizer.exe` on Windows). You can also run directly via Cargo:

```bash
cargo run -p rustifinizer-cli -- --help
```

---

## CLI Reference

### `analyze`
Inspect a codebase and print a structured summary or full JSON IR.

```bash
rustifinizer analyze ./examples/python-webapp
rustifinizer analyze ./examples/python-webapp --json
```

### `plan`
Generate an idiomatic Rust architecture blueprint (`ARCHITECTURE.md` or JSON).

```bash
rustifinizer plan ./examples/cpp-engine
rustifinizer plan ./examples/cpp-engine --out ARCHITECTURE.md
rustifinizer plan ./examples/cpp-engine --json
```

### `convert`
Run the full `analyze -> plan -> generate` pipeline, optionally verifying the output with `cargo check`, `cargo test`, and parity checks.

```bash
rustifinizer convert <source_path> -o <output_path> \
  [--runtime idiomatic|standalone] \
  [--verify] \
  [--no-assets] \
  [--no-tests] \
  [--llm-endpoint <url>] \
  [--llm-model <model>]
```

Example (zero-dependency offline Rust output with immediate verification):

```bash
rustifinizer convert ./examples/python-webapp -o ./out/python-webapp-rs --runtime standalone --verify
```

### `verify`
Audit an existing generated Rust project against its original source codebase. Exits non-zero if `cargo check`, `cargo test`, or 1-to-1 route/symbol parity fails.

```bash
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs --json
```

### `serve`
Start the interactive Rustifinizer Web Dashboard (defaults to port `3737`).

```bash
rustifinizer serve
rustifinizer serve --port 8080
```

Then open `http://127.0.0.1:3737` in your browser.

### Help & Version

```bash
rustifinizer --help
rustifinizer convert --help
rustifinizer --version
```

---

## Interactive Web UI

Running `rustifinizer serve` launches a self-contained dashboard backed by these endpoints:

- `GET /` — Dark-mode Rustifinizer Web Dashboard with 1-click example loaders, Architecture Overview, 1-to-1 Mapping tables, Generated Files code viewer, and Verification Report.
- `GET /api/health` — Service health check.
- `GET /api/examples` — Discovers demo projects under `./examples`.
- `POST /api/analyze` — Analyzes a path and returns `{ ir, plan, architecture_md }`.
- `POST /api/convert` — Runs full conversion (and optional verification) and returns `{ ir, plan, generation, verification }`.
- `POST /api/file` — Reads a generated Rust file for inline preview.

---

## Examples

Three complete example codebases are included under `examples/` to demonstrate cross-language 1-to-1 conversion:

1. **`examples/python-webapp/`** — Python Flask fullstack task tracker (`app.py`, `models.py`, `utils.py`, `requirements.txt`, `templates/index.html`, `static/style.css`, `static/app.js`) with routes `GET /`, `GET /api/health`, `GET /api/tasks`, and `POST /api/tasks`.
2. **`examples/cpp-engine/`** — C++17 3D vector math engine (`CMakeLists.txt`, `include/vector_math.hpp`, `src/vector_math.cpp`, `src/main.cpp`) with `Vec3` struct/methods and `dot`, `cross`, `magnitude`, `distance`, and `lerp` functions.
3. **`examples/js-express-api/`** — Node.js Express product & quote service (`package.json`, `server.js`, `services/pricing.js`, `public/index.html`) with routes `GET /`, `GET /api/status`, `GET /api/products`, and `POST /api/quote`.

Try converting any of them:

```bash
cargo run -p rustifinizer-cli -- convert ./examples/python-webapp -o ./target/demo_py --runtime standalone --verify
cargo run -p rustifinizer-cli -- convert ./examples/cpp-engine -o ./target/demo_cpp --runtime standalone --verify
cargo run -p rustifinizer-cli -- convert ./examples/js-express-api -o ./target/demo_js --runtime standalone --verify
```

---

## Agent Skill

Rustifinizer ships with an Agent Skill at [`.agents/skills/rustifinizer/SKILL.md`](.agents/skills/rustifinizer/SKILL.md) so AI coding agents (Antigravity, Codex, etc.) automatically discover the full `analyze -> plan -> convert -> verify` workflow when working in this repository or installing the skill from GitHub.

---

## Testing

Run the workspace test suite:

```bash
cargo test
```

## License

MIT — see [LICENSE.md](LICENSE.md). Contributions welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
