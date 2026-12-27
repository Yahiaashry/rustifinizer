# Rustifinizer

**An Agentic Rust Migration Skill + Deterministic Scaffolding & Verification Toolkit.**

Rustifinizer helps AI coding agents (Antigravity, Claude Code, Codex, Cursor, etc.) port existing codebases (Python, C/C++, JavaScript/TypeScript, Go, and fullstack web apps) into **idiomatic, compiling Rust** with 1-to-1 functional parity.

Instead of pretending a regex transpiler can magically convert arbitrary dynamic code into idiomatic Rust, Rustifinizer splits the job cleanly:
- **The deterministic CLI** analyzes the source repo, designs the Rust architecture (`ARCHITECTURE.md`), maps dependencies to Rust crates, copies static assets, generates a compiling 1-to-1 project scaffold (`MIGRATION_MAP.md`) with original source lines preserved in stub comments, and verifies compilation, tests, route/symbol parity, and **remaining stubs**.
- **The Agent Skill** ([`.agents/skills/rustifinizer/SKILL.md`](.agents/skills/rustifinizer/SKILL.md)) guides the LLM agent through porting every stub into real idiomatic Rust, wiring real state/error handling/HTTP semantics, writing behavioral parity tests, and iterating until `rustifinizer verify --strict` reports **0 stubs remaining**.

---

## How It Works (CLI + LLM Agent)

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
rustifinizer-codegen    ──► Emits Cargo.toml, compiling src/*.rs scaffold with preserved
      │                     source comments, preserved assets, and MIGRATION_MAP.md
      ▼
LLM Agent (SKILL.md)    ──► Replaces every stub with real idiomatic Rust, fixes types &
      │                     ownership, wires real routes/state, writes behavioral tests
      ▼
rustifinizer-verifier   ──► Runs `cargo check`, `cargo test`, route/symbol parity, and
                            stub-count checks (`--strict` requires 0 stubs remaining)
```

Rustifinizer is organized as a modular 7-crate Rust workspace with **zero third-party dependencies** in the toolchain itself:

| Crate | Responsibility |
| --- | --- |
| `rustifinizer-core` | Shared IR types (`CodebaseIR`, `ModuleIR`, `RouteIR`), `ArchitecturePlan`, `CodegenConfig`, `VerificationReport`, identifier normalization, and zero-dependency JSON engine. |
| `rustifinizer-analyzer` | Multi-language source walker & extractor for Python (Flask/FastAPI), C/C++ (CMake), JS/TS (Express/Node), Go, and web templates/assets. |
| `rustifinizer-architect` | Maps source ecosystems & dependencies to idiomatic Rust crates (`axum`, `tokio`, `serde`, `clap`, `thiserror`, `tracing`) and renders `ARCHITECTURE.md`. |
| `rustifinizer-codegen` | Generates compiling Rust scaffolds in **Idiomatic** (`axum`/`tokio`/`serde`) or **Standalone** (zero-dependency offline stdlib) mode, preserving original source bodies as comments for LLM porting. |
| `rustifinizer-verifier` | Executes `cargo check` and `cargo test`, audits 1-to-1 route and symbol parity, and counts remaining unimplemented stubs (`VERIFICATION_REPORT.md`). |
| `rustifinizer-web` | Pure-stdlib HTTP server and embedded dark-mode interactive Web Dashboard (`rustifinizer serve`). |
| `rustifinizer-cli` | The `rustifinizer` command-line interface exposing `analyze`, `plan`, `convert`, `verify`, and `serve`. |

---

## Agent Skill (Primary Workflow)

Rustifinizer ships with an Agent Skill at [`.agents/skills/rustifinizer/SKILL.md`](.agents/skills/rustifinizer/SKILL.md).

When you use Rustifinizer with an AI coding agent:
1. The agent runs `rustifinizer analyze` and `rustifinizer plan` to map out the repository and produce `ARCHITECTURE.md`.
2. The agent runs `rustifinizer convert` to scaffold the compiling Rust crate, copy static assets, and create `MIGRATION_MAP.md`.
3. The agent reads the original source files and **ports every preserved stub** into idiomatic Rust (proper types, `Result` error handling, ownership, shared state, exact HTTP status codes).
4. The agent replaces the generated smoke tests with **real behavioral parity tests** and loops on `cargo clippy` + `rustifinizer verify <source> <output> --strict` until **0 stubs remain** and all checks pass.

> **No binary built yet?** The skill also includes a binary-free fallback so an LLM agent can follow the same architecture, crate-mapping, and verification playbook directly.

---

## Capabilities

- **Multi-Language Analysis**: Detects Python, C++, C, TypeScript, JavaScript, Go, HTML, CSS, SQL, and manifest dependencies (`requirements.txt`, `package.json`, `CMakeLists.txt`).
- **Two Target Scaffold Runtimes**:
  - `idiomatic` *(default)*: Scaffolds a modern Rust ecosystem layout targeting `axum`, `tokio`, `serde`, `thiserror`, and `tracing`.
  - `standalone`: Scaffolds a zero-dependency Rust stdlib project that compiles and runs completely offline immediately.
- **1-to-1 Traceability**: Maps every source module, struct/class, function, and HTTP route to its Rust counterpart in `MIGRATION_MAP.md`, preserving static assets (`templates/`, `static/`, `public/`).
- **LLM Progress & Parity Verification**: Verifies compilation (`cargo check`), tests (`cargo test`), route parity %, symbol parity %, and **stubs remaining** (`--strict` fails until `0` stubs remain).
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
Run the deterministic scaffolding pipeline (`analyze -> plan -> generate compiling Rust skeleton`), optionally verifying the scaffold with `cargo check`, `cargo test`, and structural parity checks.

```bash
rustifinizer convert <source_path> -o <output_path> \
  [--runtime idiomatic|standalone] \
  [--verify] \
  [--no-assets] \
  [--no-tests]
```

Example (zero-dependency offline scaffold with immediate verification):

```bash
rustifinizer convert ./examples/python-webapp -o ./out/python-webapp-rs --runtime standalone --verify
```

### `verify`
Audit a Rust port against its original source codebase. Reports `cargo check`, `cargo test`, route parity, symbol parity, and **stubs remaining**. Pass `--strict` to also fail if any unimplemented scaffold stubs or `todo!()` markers remain.

```bash
# Structural + compile/test verification:
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs

# Strict final gate for LLM-completed ports (requires 0 stubs remaining):
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs --strict
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs --strict --json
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

- `GET /` — Dark-mode Rustifinizer Web Dashboard with 1-click example loaders, Architecture Overview, 1-to-1 Mapping tables, Generated Files code viewer, and Verification Report (including remaining stubs).
- `GET /api/health` — Service health check.
- `GET /api/examples` — Discovers demo projects under `./examples`.
- `POST /api/analyze` — Analyzes a path and returns `{ ir, plan, architecture_md }`.
- `POST /api/convert` — Generates a scaffold (and optional verification) and returns `{ ir, plan, generation, verification }`.
- `POST /api/file` — Reads a generated Rust file for inline preview.

---

## Examples

Three sample codebases are included under `examples/` to test the analysis, architecture planning, scaffolding, and LLM porting workflow:

1. **`examples/python-webapp/`** — Python Flask fullstack task tracker (`app.py`, `models.py`, `utils.py`, `requirements.txt`, `templates/index.html`, `static/style.css`, `static/app.js`) with routes `GET /`, `GET /api/health`, `GET /api/tasks`, and `POST /api/tasks`.
2. **`examples/cpp-engine/`** — C++17 3D vector math engine (`CMakeLists.txt`, `include/vector_math.hpp`, `src/vector_math.cpp`, `src/main.cpp`) with `Vec3` struct/methods and `dot`, `cross`, `magnitude`, `distance`, and `lerp` functions.
3. **`examples/js-express-api/`** — Node.js Express product & quote service (`package.json`, `server.js`, `services/pricing.js`, `public/index.html`) with routes `GET /`, `GET /api/status`, `GET /api/products`, and `POST /api/quote`.

Try scaffolding any of them:

```bash
cargo run -p rustifinizer-cli -- convert ./examples/python-webapp -o ./target/demo_py --runtime standalone --verify
cargo run -p rustifinizer-cli -- convert ./examples/cpp-engine -o ./target/demo_cpp --runtime standalone --verify
cargo run -p rustifinizer-cli -- convert ./examples/js-express-api -o ./target/demo_js --runtime standalone --verify
```

Then ask your AI coding agent to apply the `rustifinizer` skill to finish porting the remaining stubs and verify with `rustifinizer verify <source> <output> --strict`.

---

## Testing

Run the workspace test suite:

```bash
cargo test
```

## License

MIT — see [LICENSE.md](LICENSE.md). Contributions welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
