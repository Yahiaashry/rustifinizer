# Contributing to Rustifinizer

Thank you for your interest in contributing to **Rustifinizer**! We welcome bug reports, new language parsers, crate mapping improvements, codegen enhancements, documentation updates, and example projects.

---

## Development Setup

Rustifinizer is a pure-Rust, zero-external-dependency Cargo workspace. You only need a recent Rust toolchain (`rustc` / `cargo` 2021 edition).

```bash
git clone https://github.com/Yahiaashry/rustifinizer.git
cd rustifinizer
cargo test --workspace
```

> **Windows note**: Ensure the Visual Studio C++ Build Tools (`link.exe`) are available in your shell (e.g., via a Developer Command Prompt or `vcvars64.bat`).

---

## Workspace Layout

| Crate | Purpose |
| --- | --- |
| `crates/rustifinizer-core` | Shared IR types (`CodebaseIR`, `ModuleIR`, `RouteIR`), `ArchitecturePlan`, `VerificationReport`, and zero-dependency JSON codec. |
| `crates/rustifinizer-analyzer` | Source file walkers, manifest parsers, and language extractors (Python, C/C++, JS/TS, Go, web assets). |
| `crates/rustifinizer-architect` | Idiomatic Rust workspace layout planner, dependency-to-crate mapper, and `ARCHITECTURE.md` renderer. |
| `crates/rustifinizer-codegen` | 1-to-1 Rust code generator (`idiomatic` and `standalone` runtimes), asset copier, parity test generator, and `RefinementBackend` hook. |
| `crates/rustifinizer-verifier` | Automated `cargo check`, `cargo test`, and route/symbol parity verification. |
| `crates/rustifinizer-web` | Pure-stdlib HTTP server and embedded dark-mode Web Dashboard (`src/ui.html`). |
| `crates/rustifinizer-cli` | The `rustifinizer` CLI binary (`analyze`, `plan`, `convert`, `verify`, `serve`). |

---

## Making Changes

1. **Create a feature branch** from `main` (or `master`):
   ```bash
   git checkout -b feat/your-feature-name
   ```
2. **Keep the toolchain dependency-free**: Core workspace crates should remain pure Rust `std` with zero external crate dependencies unless explicitly discussed in an issue.
3. **Add tests for every change**:
   - New language/framework parsers → add unit tests in `crates/rustifinizer-analyzer`.
   - New crate mappings or layout heuristics → add unit tests in `crates/rustifinizer-architect`.
   - Codegen or runtime changes → verify generated projects compile and pass tests via `crates/rustifinizer-codegen` and `crates/rustifinizer-verifier`.
4. **Verify before opening a PR**:
   ```bash
   cargo test --workspace
   cargo run -p rustifinizer-cli -- convert ./examples/python-webapp -o ./target/test-out --runtime standalone --verify
   ```
   Ensure there are zero compiler warnings.

---

## Pull Request Guidelines

- Keep PRs focused on a single feature, language parser, or bug fix.
- Include a clear description of what changed and how it was verified.
- Update `README.md` if you add new CLI flags, supported languages, or example projects.

---

## Code of Conduct

Be respectful, constructive, and welcoming in issues, reviews, and discussions.
