---
name: rustifinizer
description: >-
  End-to-end agentic Rust migration skill for porting any codebase (Python,
  JavaScript/TypeScript, Go, C/C++, Java, Ruby, PHP, C#, or fullstack web apps)
  into idiomatic, production-quality Rust. Guides source auditing, architecture
  design, crate selection, incremental vertical-slice porting, behavioral parity
  testing, and strict zero-stub verification.
---

# Rustifinizer

Port an existing codebase from **any language** into **idiomatic, production-quality Rust** with verified behavioral parity and zero silently dropped features.

## Non-Negotiable Rules

1. **Never drop behavior silently.** Every public function, CLI flag, HTTP route, status code, JSON field, middleware, background job, config/env var, and static asset must be inventoried and accounted for.
2. **Never leave stubs behind.** Zero `todo!()`, `unimplemented!()`, placeholder handlers, or skipped edge cases at completion.
3. **Write idiomatic Rust, not translated syntax.** Do not transliterate dynamic-language patterns into `HashMap<String, serde_json::Value>`, `.clone()` everywhere, or `.unwrap()` chains. Read `references/rust-idioms.md`.
4. **Verify behavior, not just compilation.** A compiling crate with smoke tests is not a finished port. Assert real inputs, outputs, error paths, and stateful flows.
5. **Do not invent missing requirements.** If the source codebase has ambiguous runtime behavior, dead code, or a major tradeoff (e.g., async vs sync, embedded SQLite vs Postgres, keeping vs dropping a legacy endpoint), flag it explicitly to the user.

---

## End-to-End Porting Workflow

Follow all five phases in order. Do not skip phases or stop at a partial skeleton.

### Phase 1: Source Audit & Behavioral Inventory

Read the repository structure, build/dependency manifests, entry points, and existing tests before writing any Rust.

Create `<output_dir>/MIGRATION_CHECKLIST.md` capturing:
- **Entry points & interfaces**: binaries, CLI flags/subcommands, exit codes, stdin/stdout contracts, or library exports.
- **HTTP/RPC surface** (if applicable): every method, path, path/query params, headers, auth/middleware, status codes (`200`, `201`, `400`, `401`, `404`, `409`, `500`), request/response JSON shapes, and static assets/templates.
- **Core domain logic**: every module, struct/class, pure algorithm, state transition, validation rule, and side effect.
- **State, I/O & config**: env vars, config files, databases, caches, filesystem paths, background tasks, and graceful shutdown.
- **Existing tests**: list existing test suites and fixtures to port as behavioral parity baselines.

If the source codebase has a working test suite, run it first (when feasible) to establish ground-truth behavior.

### Phase 2: Idiomatic Rust Architecture Blueprint

Before generating code, read `references/architecture-blueprint.md` and `references/crate-mappings.md`, then write `<output_dir>/ARCHITECTURE.md`:
1. **Crate & layer layout**: Choose `Library + binary` (`src/lib.rs` + `src/main.rs`) or a `Cargo workspace`, separating pure domain logic from HTTP/CLI/DB adapters with dependencies pointing inward.
2. **Crate selection**: Pick standard, well-maintained crates with minimal feature flags. Avoid pulling in `tokio` or heavy dependencies when `std` suffices.
3. **Domain, state & error model**: Define core `struct`s, tagged `enum`s, error hierarchy (`thiserror` for typed domain errors, `anyhow` at the binary edge), concurrency model, and shared state ownership (`AppState`, pools, `Arc<RwLock<_>>`, or channels).
4. **Module map & slice order**: Map source files to idiomatic Rust modules—consolidating fragmented files or splitting god-files where it improves clarity—while recording every mapping in `MIGRATION_CHECKLIST.md` and defining the vertical-slice porting order.

For large repositories (>15 files or multiple services), present `ARCHITECTURE.md` and the vertical-slice porting order to the user before coding.

### Phase 3: Scaffold & Core Domain First

1. Initialize the Rust project (`Cargo.toml`, `src/lib.rs`, `src/main.rs`) with clean, minimal dependencies.
2. Copy any static assets, templates, migrations, or fixtures that the app serves or embeds.
3. Implement core domain types, configuration loading, and error types first.
4. Run `cargo check --all-targets` immediately to establish a green baseline.

### Phase 4: Incremental Vertical-Slice Porting

Consult `references/rust-idioms.md` and port the codebase slice by slice (e.g., core math/domain → persistence/state → API routes/CLI commands → middleware/assets):

1. **Read the original source file carefully**—do not guess function behavior from filenames or signatures.
2. **Preserve exact external contracts**:
   - Match JSON field names (`#[serde(rename = "...")]` or `#[serde(rename_all = "camelCase")]` where needed).
   - Match HTTP status codes, content types, error payload shapes, CLI flags, and exit codes.
   - Preserve numeric precision, sorting order, pagination defaults, and boundary conditions.
3. **Apply real Rust idioms**:
   - Use `enum`s for states, variants, and protocol messages instead of string flags or optional-field bags.
   - Return `Result<T, E>` and propagate with `?`; never `.unwrap()` or `.expect()` on untrusted user/network/file input.
   - Borrow (`&str`, `&[T]`, `&T`) in function parameters unless ownership is genuinely needed.
   - Avoid blocking operations inside `tokio` async handlers (use async I/O or `tokio::task::spawn_blocking`).
4. **Check off each item in `MIGRATION_CHECKLIST.md`** as you port it, and run `cargo check --all-targets && cargo test` after every slice.

### Phase 5: Behavioral Parity Tests & Strict Verification Gate

1. **Write real parity tests** in `tests/` (integration tests) and `#[cfg(test)]` modules (unit tests):
   - Port existing test cases from the source repo.
   - Test happy paths, edge cases, invalid inputs, and error status codes.
   - For web apps, test full request/response lifecycles (e.g., `tower::ServiceExt::oneshot` with `axum::Router` or an ephemeral local port) including stateful flows (`POST` → `GET` → `PATCH` → `DELETE`).
   - For CLIs, test actual invocations, stdout/stderr, and exit codes.
2. **Remove temporary lint suppressions** (`#![allow(dead_code, unused_variables, ...)]`) and fix real warnings cleanly.
3. **Run the verification script** bundled with this skill:

```bash
python3 <skill_dir>/scripts/verify_port.py <output_dir>
```

*(On Windows, use `python` or `py -3` if `python3` is unavailable. If Python is unavailable, run `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and search `src/` for `todo!(`, `unimplemented!(`, `FIXME`, and `.unwrap()` manually.)*

### Completion Criteria

A port is complete **only** when every one of these passes:
- `cargo check --all-targets` passes with zero errors.
- `cargo clippy --all-targets -- -D warnings` passes with zero warnings.
- `cargo test` passes with real behavioral assertions (not placeholder smoke tests).
- `verify_port.py` reports **0 stubs** (`todo!()`, `unimplemented!()`, stub markers) in `src/`.
- **100% of `MIGRATION_CHECKLIST.md`** items are implemented and checked off (or explicitly deferred with user approval).

---

## Bundled Resources

- `references/architecture-blueprint.md` — Crate layout, layering, ownership/concurrency architecture, error boundaries, and the `ARCHITECTURE.md` template.
- `references/crate-mappings.md` — Idiomatic Rust crate mappings for Python, JS/TS, Go, C/C++, Java, Ruby, PHP, and C#.
- `references/rust-idioms.md` — Concrete before/after patterns for writing real, idiomatic Rust during migrations.
- `scripts/verify_port.py` — Zero-dependency verification gate (`cargo check`, `cargo clippy`, `cargo test`, and stub/unwrap/lint-suppression audit).
