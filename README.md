# Rustifinizer

**An Agentic LLM Skill for porting any codebase into idiomatic Rust—backed by a lean, zero-dependency architecture & verification CLI.**

Rustifinizer gives AI coding agents (Antigravity, Claude Code, Codex, Cursor, etc.) a complete, repeatable workflow to take an existing project in **Python, C/C++, JavaScript/TypeScript, Go, or a fullstack web stack**, inspect every module, route, struct, function, dependency, and static asset, build a full **Rust architecture map**, and **port that entire architecture and every function in the codebase into real, idiomatic Rust** with verified behavioral parity.

---

## Why Rustifinizer Exists

Trying to deterministically transpile dynamic languages (like Python or JavaScript) into idiomatic Rust with regex or static rules always fails on real code—you end up with broken types or empty stubs. On the other hand, asking an LLM to *"rewrite this repo in Rust"* without structure leads to missed routes, forgotten helper functions, inconsistent module layouts, and unverified behavior.

**Rustifinizer combines the best of both worlds:**

1. **Deterministic Analysis & Architecture Map (`rustifinizer` CLI):** Walks the source repository, extracts a language-agnostic Intermediate Representation (modules, classes/structs, functions, HTTP routes, dependencies, static assets), designs an idiomatic Rust workspace & crate blueprint (`ARCHITECTURE.md`), and scaffolds a compiling 1-to-1 Rust project with full traceability (`MIGRATION_MAP.md`) and original source code preserved as comments inside stubbed functions.
2. **Agentic Semantic Porting ([`SKILL.md`](.agents/skills/rustifinizer/SKILL.md)):** Guides the LLM agent to read the architecture map and original source files, port **every function, method, struct, and HTTP handler** into real idiomatic Rust (proper types, ownership, `Result` error handling, shared state, exact HTTP status codes and payloads), and replace starter smoke tests with real behavioral parity tests.
3. **Strict Zero-Stub Verification (`rustifinizer verify --strict`):** Runs `cargo check`, `cargo test`, 1-to-1 route parity, 1-to-1 symbol parity, and counts any remaining unimplemented stubs (`Stubs Left`)—only passing when **0 stubs remain** and every check is green.

---

## How the Pipeline Works

```text
Source Codebase (Python / C++ / JS / TS / Go / Fullstack Web)
      │
      ▼
1. rustifinizer analyze  ──► Extracts CodebaseIR (modules, structs, functions,
      │                      HTTP routes, dependencies, static assets)
      ▼
2. rustifinizer plan     ──► Builds the Rust Architecture Map (ARCHITECTURE.md:
      │                      workspace layout, crate mappings, module graph)
      ▼
3. rustifinizer convert  ──► Scaffolds a compiling 1-to-1 Rust skeleton, copies
      │                      static assets, and emits MIGRATION_MAP.md + stubs
      ▼
4. LLM Agent (SKILL.md)  ──► Ports every stubbed function, struct, and route into
      │                      real idiomatic Rust + writes behavioral parity tests
      ▼
5. rustifinizer verify   ──► Runs `cargo check`, `cargo test`, route/symbol parity,
   --strict                  and enforces 0 remaining stubs
```

---

## Using the Agent Skill

The skill lives at [`.agents/skills/rustifinizer/SKILL.md`](.agents/skills/rustifinizer/SKILL.md) and is automatically discovered by skill-compatible AI coding agents.

When you ask your agent to port a project with Rustifinizer, it follows this 5-step loop:
1. **Analyze** the source repo (`rustifinizer analyze`) and inspect the real source files.
2. **Map the architecture** (`rustifinizer plan --out ARCHITECTURE.md`) with idiomatic Rust crate mappings (`axum`, `tokio`, `serde`, `reqwest`, `clap`, `sqlx`, `thiserror`, `tracing`).
3. **Scaffold** the compiling 1-to-1 Rust project (`rustifinizer convert`) with static assets preserved and `MIGRATION_MAP.md` generated.
4. **Port every function & route**—eliminating every preserved stub comment, refining types/ownership/error handling, and wiring real state and HTTP semantics.
5. **Verify** with real behavioral parity tests, `cargo clippy --all-targets`, and `rustifinizer verify <source> <output> --strict` until **0 stubs remain**.

> **No binary built yet?** [`SKILL.md`](.agents/skills/rustifinizer/SKILL.md) includes a binary-free fallback so any LLM agent can still follow the exact same architecture-mapping, porting, and verification playbook directly.

---

## Workspace Architecture

The companion CLI is a lean 6-crate Rust workspace with **zero third-party dependencies**:

| Crate | Responsibility |
| --- | --- |
| `rustifinizer-core` | Shared IR types (`CodebaseIR`, `ModuleIR`, `RouteIR`), `ArchitecturePlan`, `CodegenConfig`, `VerificationReport`, identifier normalization, and zero-dependency JSON engine. |
| `rustifinizer-analyzer` | Multi-language source walker & extractor for Python (Flask/FastAPI), C/C++ (CMake), JS/TS (Express/Node), Go, and web templates/assets. |
| `rustifinizer-architect` | Maps source ecosystems & dependencies to idiomatic Rust crates and renders `ARCHITECTURE.md`. |
| `rustifinizer-codegen` | Generates compiling 1-to-1 Rust scaffolds in **Idiomatic** (`axum`/`tokio`/`serde`) or **Standalone** (zero-dependency offline stdlib) mode with `MIGRATION_MAP.md` and preserved source comments. |
| `rustifinizer-verifier` | Executes `cargo check` and `cargo test`, audits 1-to-1 route and symbol parity, and counts remaining unimplemented stubs (`VERIFICATION_REPORT.md`). |
| `rustifinizer-cli` | The `rustifinizer` CLI exposing `analyze`, `plan`, `convert`, and `verify`. |

---

## Building the CLI

```bash
cargo build --release
```

Binary output: `target/release/rustifinizer` (or `target\release\rustifinizer.exe` on Windows). You can also invoke it directly via Cargo:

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
Generate an idiomatic Rust architecture map (`ARCHITECTURE.md` or JSON).

```bash
rustifinizer plan ./examples/cpp-engine
rustifinizer plan ./examples/cpp-engine --out ARCHITECTURE.md
rustifinizer plan ./examples/cpp-engine --json
```

### `convert`
Run `analyze -> plan -> generate` to emit a compiling 1-to-1 Rust scaffold with `MIGRATION_MAP.md`, copied static assets, and preserved source comments ready for LLM porting.

```bash
rustifinizer convert <source_path> -o <output_path> \
  [--runtime idiomatic|standalone] \
  [--verify] \
  [--no-assets] \
  [--no-tests]
```

- `--runtime idiomatic` *(default)* — targets `axum`, `tokio`, `serde`, `tower-http`, `thiserror`, and `tracing`.
- `--runtime standalone` — zero-dependency Rust `std` scaffold that compiles and runs offline immediately.

### `verify`
Audit a Rust port against its original source codebase (`cargo check`, `cargo test`, route parity, symbol parity, and remaining stubs).

```bash
# Check compilation, tests, parity, and see how many stubs remain:
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs

# Final completion gate (fails if any stubs or todo!() markers remain):
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs --strict
rustifinizer verify ./examples/python-webapp ./out/python-webapp-rs --strict --json
```

---

## Examples

Three sample projects are included under `examples/` to test the full architecture-map -> scaffold -> LLM porting -> strict verification workflow:

1. **`examples/python-webapp/`** — Python Flask fullstack task tracker (`app.py`, `models.py`, `utils.py`, `templates/`, `static/`) with `GET /`, `GET /api/health`, `GET /api/tasks`, and `POST /api/tasks`.
2. **`examples/cpp-engine/`** — C++17 3D vector math engine (`CMakeLists.txt`, `include/vector_math.hpp`, `src/vector_math.cpp`, `src/main.cpp`).
3. **`examples/js-express-api/`** — Node.js Express product & quote API (`package.json`, `server.js`, `services/pricing.js`, `public/index.html`).

```bash
cargo run -p rustifinizer-cli -- convert ./examples/python-webapp -o ./target/demo_py --runtime standalone --verify
```

Then have your AI coding agent apply the `rustifinizer` skill to port all remaining stubs and pass `rustifinizer verify ./examples/python-webapp ./target/demo_py --strict`.

---

## Testing

```bash
cargo test
```

## License

MIT — see [LICENSE.md](LICENSE.md). Contributions welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
