# Rust Architecture Blueprint Guide

Use this reference in **Phase 2** to design a clean, idiomatic Rust architecture before writing code. A great Rust port does not blindly copy the source language's folder tree—it reshapes the codebase around Rust's ownership model, module privacy, and crate boundaries while preserving 100% of external behavior.

---

## 1. Choosing the Crate Layout

| Project Profile | Recommended Layout | Why |
| --- | --- | --- |
| Small CLI, script, or single-purpose tool (< ~1,500 LOC) | **Library + Binary** (`src/lib.rs` + `src/main.rs`) | Thin `main.rs` parses args/env and calls `lib.rs`; integration tests in `tests/` can test the real logic directly. |
| Single web service / API / worker (1,500–15,000 LOC) | **Library + Binary** with layered modules (`src/domain/`, `src/adapters/`, `src/api/`, `src/config.rs`, `src/error.rs`) | Clear module privacy (`pub(crate)`) without workspace boilerplate; fast incremental builds. |
| Multi-service repo, CLI + server + SDK, or large system (> 15,000 LOC) | **Cargo Workspace** (`crates/<name>-core`, `crates/<name>-storage`, `crates/<name>-server`, `crates/<name>-cli`) | Enforces acyclic dependency direction at compile time, enables parallel crate compilation, and shares `[workspace.dependencies]`. |

**Rule of thumb:** Never put all logic inside `src/main.rs`. Always expose a testable library entry point (`src/lib.rs` with `build_router(state)` or `run(config)`).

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

- **Pure Domain Core**: Zero dependency on `axum`, `clap`, `sqlx`, or `reqwest`. Contains validated structs, state-machine enums, pure business rules, and typed domain errors (`thiserror`). Instant to unit-test without mocks.
- **Ports (Traits)**: Only introduce a `trait` when there are multiple implementations or an external I/O boundary worth mocking in tests (e.g., `PaymentGateway`, `TaskRepository`). Do not create Java-style single-implementation interfaces for pure logic.
- **Adapters & Entrypoints**: Translate wire formats (HTTP JSON, CLI flags, SQL rows) into domain types at the edge, call domain/service functions, and map domain errors back to HTTP status codes or CLI exit codes.

---

## 3. Ownership, State & Concurrency Architecture

Decide the concurrency and state model **explicitly** in `ARCHITECTURE.md`:

- **Pure sync / CPU-bound** (CLIs, compilers, math engines, parsers): Do **not** pull in `tokio`. Use `std` + `rayon` for data parallelism if needed.
- **I/O-bound network services** (APIs, proxies, scrapers, bots): Use `tokio` (`macros`, `rt-multi-thread`, `signal`) with `axum` / `reqwest` / `sqlx`.
- **Shared state**:
  - Prefer immutable `Arc<Config>` for configuration.
  - For database-backed apps, hold the connection pool (`sqlx::PgPool` / `SqlitePool`, which is already `Clone` + `Arc`-backed) directly in `AppState`.
  - For in-memory mutable state: use `Arc<std::sync::RwLock<T>>` (short non-async critical sections) or `Arc<tokio::sync::RwLock<T>>` (only if held across `.await`), or actor/channel ownership (`tokio::sync::mpsc`) when complex coordination is needed.
- **Graceful shutdown**: Wire `tokio::signal::ctrl_c()` (and `SIGTERM` on Unix) into `axum::serve(...).with_graceful_shutdown(...)` and background task cancellation.

---

## 4. Error Architecture

1. **Domain & library modules**: Define structured enums with `thiserror::Error` (e.g., `ValidationError`, `NotFound`, `Conflict`, `StorageError`).
2. **HTTP boundary**: Implement `axum::response::IntoResponse` once on `AppError` so handlers stay clean with `?` and always emit consistent status codes and JSON error bodies matching the original service.
3. **CLI / binary entrypoint**: Use `anyhow::Result<()>` in `main.rs`, attach context with `.context(...)`, and map specific errors to exact original exit codes.

---

## 5. Required `ARCHITECTURE.md` Blueprint Template

Write `<output_dir>/ARCHITECTURE.md` using this structure before coding:

```markdown
# <Project Name> — Rust Architecture Blueprint

## 1. Crate & Module Layout
- Layout: <Library + Binary | Cargo Workspace>
- Module / crate tree with one-line responsibility per module.

## 2. Dependency & Crate Selections
| Capability | Source Library | Rust Crate | Features | Rationale |
| --- | --- | --- | --- | --- |

## 3. Core Domain Types & Invariants
- Key structs, tagged enums, and newtypes.

## 4. State, Concurrency & I/O Model
- Sync vs async runtime, shared state ownership, DB/file/network boundaries, graceful shutdown.

## 5. Error & Contract Mapping
- Error enum -> HTTP status / CLI exit code mapping.
- Wire-format compatibility notes (JSON casing, headers, static assets).

## 6. Vertical-Slice Porting Order
1. Slice 1: Core domain + config + errors
2. Slice 2: ...
```
