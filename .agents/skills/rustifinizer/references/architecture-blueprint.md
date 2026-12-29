# Rust Architecture Blueprint Guide

Use this reference in **Phase 2** to design a clean, idiomatic Rust architecture before writing code. Research on repository-level translation to Rust shows two dominant failure modes: (1) blindly copying the source language's folder tree and object graph, and (2) translating leaf functions bottom-up without a **global ownership & mutability plan**. This guide prevents both.

---

## 1. Choosing the Crate Layout

| Project Profile | Recommended Layout | Why |
| --- | --- | --- |
| Small CLI, script, or single-purpose tool (< ~1,500 LOC) | **Library + Binary** (`src/lib.rs` + `src/main.rs`) | Thin `main.rs` parses args/env and calls `lib.rs`; integration tests in `tests/` test real logic directly. |
| Single web service / API / worker (1,500–15,000 LOC) | **Library + Binary** with layered modules (`src/domain/`, `src/adapters/`, `src/api/`, `src/config.rs`, `src/error.rs`) | Clean module privacy (`pub(crate)`) without workspace overhead; fast incremental builds. |
| Multi-service repo, CLI + server + SDK, or large system (> 15,000 LOC) | **Cargo Workspace** (`crates/<name>-core`, `crates/<name>-storage`, `crates/<name>-server`, `crates/<name>-cli`) | Enforces acyclic dependency direction at compile time, enables parallel crate compilation, and centralizes `[workspace.dependencies]` + `[workspace.lints]`. |

**Rule of thumb:** Never put business logic inside `src/main.rs`. Always expose a testable library entry point (`src/lib.rs` with `build_router(state)` or `run(config)`).

---

## 2. Layering & Dependency Direction

Design dependencies to point **inward** toward pure domain types:

```text
  [ Entrypoints: main.rs / HTTP routes / CLI commands ]
                          │
                          ▼
  [ Application Services / Use Cases + Ports (Traits) ]
                          │
                          ▼
  [ Pure Domain Core: structs, enums, invariants, math ]
                          ▲
                          │
  [ Adapters: SQLx/DB, HTTP clients, filesystem, cache ]
```

- **Pure Domain Core**: Zero dependency on `axum`, `clap`, `sqlx`, or `reqwest`. Holds validated structs, state-machine enums, pure algorithms, and typed domain errors (`thiserror`). Instant to unit-test without mocks.
- **Ports (Traits)**: Introduce a `trait` only when there are multiple implementations or an external I/O boundary worth mocking in tests (e.g., `TaskRepository`, `PaymentGateway`). Avoid single-implementation Java-style interfaces for pure logic.
- **Adapters & Entrypoints**: Translate wire formats (HTTP JSON, CLI flags, SQL rows) into domain types at the edge, call domain/service functions, and map domain errors back to exact HTTP status codes or CLI exit codes.

---

## 3. Global Ownership, Mutability & Breaking Cycles

Before translating leaf modules bottom-up, map **global ownership and aliasing** across the whole codebase:

- **Decide single owners**: Every piece of mutable data should have one clear owner (e.g., `Store`, `Engine`, `AppState`, or an actor task), with callers receiving `&T`, `&mut T`, or lightweight `Copy` IDs.
- **Break circular module imports**: Dynamic languages (Python, JS/TS, Ruby) and OOP codebases often have circular imports. Extract shared types/traits into a leaf `domain` or `types` module so the Rust module/crate graph is a strict DAG.
- **Break `parent <-> child` and graph cycles**: Do **not** transliterate doubly-linked trees, DOMs, observers, or cyclic object graphs into `Rc<RefCell<T>>` / `Arc<Mutex<T>>` webs. Use **arena / index handles** (`Vec<Node>` + `struct NodeId(usize)`, or `HashMap<Id, Entity>`, or `slotmap`) so nodes reference each other by `Copy` IDs with zero lifetime headaches.
- **Prefer immutable config**: Parse environment/config once into `Config`, wrap in `Arc<Config>` if shared across tasks.

---

## 4. Concurrency, State & Runtime Architecture

Choose the concurrency model **explicitly** in `ARCHITECTURE.md`:

- **Pure sync / CPU-bound** (CLIs, parsers, compilers, math engines): Do **not** pull in `tokio`. Use `std` + `rayon` for data parallelism if needed.
- **I/O-bound network services** (APIs, proxies, scrapers, bots): Use `tokio` (`macros`, `rt-multi-thread`, `signal`) with `axum` / `reqwest` / `sqlx`.
- **Shared state**:
  - Database-backed apps: hold the pool (`sqlx::PgPool` / `SqlitePool`, already `Clone` + `Arc`-backed) directly in `AppState`.
  - Short in-memory critical sections (no `.await` while locked): `Arc<std::sync::RwLock<T>>` or `Arc<std::sync::Mutex<T>>`.
  - Held across `.await`: `Arc<tokio::sync::RwLock<T>>` or an actor owning the state behind a `tokio::sync::mpsc` channel.
- **Graceful shutdown**: Wire `tokio::signal::ctrl_c()` (and `SIGTERM` on Unix) into `axum::serve(...).with_graceful_shutdown(...)` and background task cancellation.

---

## 5. Error Boundaries & Modern Lint Hygiene

1. **Domain & library modules**: Define structured enums with `thiserror::Error` (e.g., `Validation`, `NotFound`, `Conflict`, `Storage`).
2. **HTTP boundary**: Implement `axum::response::IntoResponse` once on `AppError` so handlers propagate cleanly with `?` and emit exact original status codes and JSON error shapes.
3. **CLI / binary entrypoint**: Use `anyhow::Result<()>` in `main.rs`, attach `.context(...)`, and map specific error variants to exact original exit codes.
4. **Cargo lints** (add to `Cargo.toml` or `[workspace.lints]`):
   ```toml
   [lints.rust]
   unsafe_code = "forbid" # omit or use "warn" only if genuine FFI is required

   [lints.clippy]
   unwrap_used = "warn"
   expect_used = "warn"
   ```
   When enabling `unwrap_used` / `expect_used`, add a 2-line `clippy.toml` at the workspace root so `cargo clippy --all-targets -- -D warnings` still allows `.unwrap()`/`.expect()` inside tests:
   ```toml
   allow-unwrap-in-tests = true
   allow-expect-in-tests = true
   ```
   Use `edition = "2024"` when `rustc >= 1.85` is installed; otherwise use `edition = "2021"`.

---

## 6. Topological Porting & Differential Parity Strategy

Order the migration **bottom-up** along the dependency graph (reverse call order):
1. **Slice 1 (Leaf Core)**: Domain types, newtypes, invariants, pure algorithms, typed errors, config.
2. **Slice 2 (Adapters / State)**: Persistence, storage traits, external HTTP clients, caching.
3. **Slice 3 (Application Services)**: Orchestration logic consuming already-compiled Slice 1–2 signatures.
4. **Slice 4 (Entrypoints & Assets)**: HTTP routes/middleware, CLI subcommands, static assets/templates.
5. **Slice 5 (Adversarial Differential Verification)**: Run golden inputs, edge cases, and error payloads against both original and Rust implementations (where runnable) to prove behavioral equivalence.

---

## 7. Required `ARCHITECTURE.md` Blueprint Template

Write `<output_dir>/ARCHITECTURE.md` using this structure before coding:

```markdown
# <Project Name> — Rust Architecture Blueprint

## 1. Crate & Module Layout
- Layout: <Library + Binary | Cargo Workspace>
- Edition: <2024 | 2021>
- Module / crate tree with one-line responsibility per module.

## 2. Dependency & Crate Selections
| Capability | Source Library | Rust Crate | Features | Rationale |
| --- | --- | --- | --- | --- |

## 3. Global Ownership, Mutability & Cycle-Breaking
- Primary owners of mutable state and borrowing conventions (`&T` / `&mut T`).
- Any source circular imports or object-graph cycles and how they are resolved (e.g., extracted domain module, arena/ID handles).

## 4. State, Concurrency & I/O Model
- Sync vs async runtime, shared state ownership, DB/file/network boundaries, graceful shutdown.

## 5. Error & External Contract Mapping
- Error enum -> HTTP status / CLI exit code mapping.
- Wire-format compatibility notes (JSON casing, headers, static assets, numeric/ordering edge cases).

## 6. Topological Vertical-Slice Porting Order
1. Slice 1 (Leaf Core): ...
2. Slice 2 (Adapters/State): ...
3. Slice 3 (Services): ...
4. Slice 4 (Entrypoints): ...
```
