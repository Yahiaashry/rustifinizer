---
name: rustifinizer
description: >-
  End-to-end agentic Rust migration skill for architecting and porting any
  existing codebase (Python, JavaScript/TypeScript, Go, C/C++, Java, Ruby, PHP,
  C#, or fullstack web apps) into idiomatic, memory-safe Rust with verified
  behavioral parity. Use when migrating or rewriting an existing project into
  Rust. Do not use for greenfield Rust projects or routine edits to an existing
  Rust codebase.
---

# Rustifinizer

Port an existing codebase from **any language** into **idiomatic, safe, production-quality Rust** with verified behavioral parity and zero silently dropped features.

The workflow is grounded in repository-level Rust translation research (dependency-guided topological ordering, upfront global ownership mapping, dual code-test porting, two-stage semantic-then-idiomatic refinement, and adversarial differential verification).

## Non-Negotiable Rules

1. **Never overwrite source files destructively.** Default to a clean target directory (e.g., `<repo>-rs/` or `rust/`) unless the user explicitly asks for an in-place rewrite.
2. **Never drop behavior silently.** Every public function, CLI flag, HTTP route, status code, JSON field, middleware, background job, config/env var, and static asset must be inventoried in `MIGRATION_CHECKLIST.md`.
3. **Never leave stubs behind.** Zero `todo!()`, `unimplemented!()`, placeholder handlers, or skipped edge cases at completion.
4. **Map global ownership before bottom-up coding.** Never translate files in arbitrary order or guess ownership per-function in isolation—establish the call-graph order and global ownership/mutability model first.
5. **Write idiomatic Rust, not translated syntax.** Never transliterate dynamic-language code into `HashMap<String, serde_json::Value>`, `.clone()` everywhere, `Rc<RefCell<_>>` soup, or `.unwrap()` chains. Read `references/rust-idioms.md`.
6. **Verify behavior adversarially, not just compilation.** Assert real inputs, outputs, edge cases, and error paths against the original system's behavior—never settle for smoke tests or zero executed tests.
7. **Do not invent missing requirements.** If the source codebase has ambiguous runtime behavior, dead code, or a major tradeoff (e.g., sync vs async, embedded SQLite vs Postgres, keeping vs dropping a legacy endpoint), surface it explicitly to the user.

---

## End-to-End Porting Workflow

Follow all five phases in order. Do not skip phases or stop at a partial skeleton.

### Phase 1: Source Audit, Dependency Graph & Ground-Truth Capture

Read the repository layout, build/dependency manifests, entry points, and existing tests before writing any Rust.

1. **Capture ground-truth behavior first**: If the source repo can be run locally, execute its existing test suite (or sample CLI/HTTP invocations) to record concrete golden inputs, outputs, status codes, and exit codes.
2. **Build the dependency / call graph**: Identify leaf/core modules, callers, entrypoints, and any **circular dependencies or shared object-graph cycles** (strongly connected components) that must be broken in Rust.
3. **Create `<output_dir>/MIGRATION_CHECKLIST.md`** using `- [ ]` checkboxes covering:
   - **Entry points & interfaces**: binaries, CLI flags/subcommands, exit codes, stdin/stdout contracts, library exports.
   - **HTTP/RPC surface** (if applicable): every method, path, params, headers, auth/middleware, status codes, request/response JSON shapes, and static assets/templates.
   - **Core domain logic**: every module, struct/class, pure algorithm, state transition, validation rule, and side effect.
   - **State, I/O & config**: env vars, config files, databases, caches, filesystem paths, background tasks, and graceful shutdown.
   - **Existing tests & golden fixtures**: every test suite or golden scenario to reproduce.

### Phase 2: Global Ownership & Architecture Blueprint

Read `references/architecture-blueprint.md` and `references/crate-mappings.md`, then write `<output_dir>/ARCHITECTURE.md` before coding:

1. **Crate & layer layout**: Choose `Library + binary` (`src/lib.rs` + `src/main.rs`) or a `Cargo workspace`, with dependencies pointing inward toward a pure domain core (zero HTTP/CLI/DB imports in domain modules).
2. **Global ownership, mutability & cycle-breaking plan**: Explicitly decide who owns each core data structure, what is borrowed (`&T` / `&mut T`) vs shared (`Arc<RwLock<_>>`, pools, channels), and how any source-language circular imports or `parent <-> child` graphs will be refactored (shared domain types, arena/ID handles).
3. **Crate selection & lint hygiene**: Pick standard, well-maintained crates with minimal feature flags. Avoid `tokio` when pure sync `std` suffices. Configure strict workspace/crate lints (`clippy`, `unsafe_code = "forbid"` when no FFI).
4. **Topological porting order**: Order slices **bottom-up** (leaf types & pure domain → state/storage adapters → services → HTTP/CLI entrypoints) so every caller compiles against real, already-verified Rust signatures.

For large repositories (>15 files or multiple services), present `ARCHITECTURE.md` and the topological porting order to the user before coding.

### Phase 3: Scaffold & Core Domain Foundation

1. Initialize the Rust project (`Cargo.toml`, `src/lib.rs`, `src/main.rs`, or workspace crates) with minimal features and clean lint settings.
2. Copy static assets, templates, SQL migrations, or fixtures required at runtime.
3. Implement core domain types, configuration loading, and typed error enums first.
4. Run `cargo check --workspace --all-targets` immediately to lock in a green baseline.

### Phase 4: Topologically Ordered Dual Code-Test Porting

Read `references/rust-idioms.md` and port **slice by slice in topological order**:

1. **Read the actual source file** for the slice—never guess behavior from names or signatures.
2. **Dual code + test per slice**: Implement the Rust module *and* its unit/differential tests together before moving up the call graph. Feed the newly compiled Rust signatures forward as ground-truth context for callers.
3. **Two-stage refinement for complex logic**: For intricate algorithms, pointer-heavy C/C++, or tricky state machines, first achieve **exact behavioral parity** passing all tests, then immediately run an **idiomatic & safety refinement pass** (removing unnecessary `unsafe`, `.clone()`, `.unwrap()`, and allocations while keeping every test green).
4. **Preserve exact external contracts**:
   - Match JSON field casing/names (`#[serde(rename = "...")]` / `rename_all`), HTTP status codes, content types, error payloads, CLI flags, and exit codes.
   - Preserve numeric precision, sorting order, pagination defaults, and boundary semantics.
5. **Compiler-feedback loop**: After every slice, run `cargo check --workspace --all-targets && cargo test --workspace`, fix all diagnostics immediately, and check off completed items in `MIGRATION_CHECKLIST.md` (`- [x]`).

### Phase 5: Adversarial Differential Testing & Strict Verification Gate

1. **Adversarial parity pass**: Put on a skeptic's hat and actively try to break the Rust port against the original behavior:
   - Boundary values (empty inputs, `0`, negative numbers, integer overflow, max lengths, Unicode/non-UTF-8).
   - Error paths and invalid payloads (verify exact HTTP status codes, error JSON shapes, and CLI exit codes).
   - Stateful & concurrent flows (e.g., `POST` → `GET` → `PATCH` → `DELETE`, parallel requests via `tower::ServiceExt::oneshot`, isolated `AppState`).
   - Differential/golden checks comparing original outputs vs. Rust outputs on identical inputs where runnable.
2. **Remove temporary lint suppressions** (`#![allow(dead_code, unused_variables, ...)]`) and resolve all compiler/clippy warnings cleanly.
3. **Run the bundled verification gate**:

```bash
python3 <skill_dir>/scripts/verify_port.py <output_dir>
```

*(On Windows, use `python` or `py -3` if `python3` is unavailable. If Python is unavailable, run `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, verify >0 tests ran, verify 0 unchecked `- [ ]` items in `MIGRATION_CHECKLIST.md`, and scan `src/` for `todo!(`, `unimplemented!(`, `FIXME`, `unsafe`, and `.unwrap()` manually.)*

### Completion Criteria

A port is complete **only** when every check passes:
- `cargo check --workspace --all-targets` passes with zero errors.
- `cargo clippy --workspace --all-targets -- -D warnings` passes with zero warnings.
- `cargo test --workspace` passes with **>0 real behavioral tests** executed (never placeholder smoke tests).
- `verify_port.py` reports **0 stubs** (`todo!()`, `unimplemented!()`, stub markers) in `src/`.
- **0 unchecked `- [ ]` items** remain in `MIGRATION_CHECKLIST.md` (unless explicitly deferred with user approval).

---

## Bundled Resources

- `references/architecture-blueprint.md` — Crate/workspace layout, inward layering, global ownership & cycle-breaking, concurrency, error boundaries, and the `ARCHITECTURE.md` template.
- `references/crate-mappings.md` — Idiomatic Rust crate mappings for Python, JS/TS, Go, C/C++, Java, Ruby, PHP, and C#.
- `references/rust-idioms.md` — Concrete before/after patterns for idiomatic, memory-safe Rust migrations.
- `scripts/verify_port.py` — Zero-dependency verification gate (`cargo check`, `cargo clippy`, `cargo test` with >0 test enforcement, stub audit, checklist check, and advisory `unsafe`/`unwrap`/`allow` metrics).
