# Idiomatic Rust Migration Patterns

Read this reference before Phase 4 (Porting). The biggest failure mode in LLM-driven Rust ports is writing "Python/JS/Go in Rust syntax." Apply these patterns instead.

## 1. Replace Untyped Maps & Bag-of-Optionals with Typed Structs and Enums

**Avoid:**
```rust
// Direct transliteration of a Python dict / JS object
let mut payload: HashMap<String, serde_json::Value> = HashMap::new();
```

**Prefer:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    pub title: String,
    #[serde(default)]
    pub priority: Priority,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
}
```
Use `enum`s with associated data (`enum Event { Created { id: u64 }, Deleted { id: u64 } }`) instead of a struct with a `kind: String` field and five `Option<...>` fields.

## 2. Structured Errors Instead of `.unwrap()` or `Result<T, String>`

**Avoid:**
```rust
let val = map.get("id").unwrap().parse::<u64>().unwrap();
```

**Prefer:**
Define a domain error enum with `thiserror`, and for web apps implement `axum::response::IntoResponse` once so every handler can use `?`:

```rust
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("invalid input: {0}")]
    BadRequest(String),
    #[error("resource not found: {0}")]
    NotFound(String),
    #[error("internal error")]
    Internal(#[from] anyhow::Error),
}
```
Only use `.expect("invariant reason")` for provably impossible states (e.g., a compile-time constant regex), never for user input, files, env vars, or network responses.

## 3. Borrow in Signatures; Own in Structs

- Accept `&str` instead of `String` (or `impl AsRef<Path>` instead of `PathBuf`) in read-only functions.
- Accept `&[T]` instead of `&Vec<T>`.
- Return owned types (`String`, `Vec<T>`, structs) unless returning a clear borrow tied to an input lifetime.
- Do not sprinkle `.clone()` blindly to silence the borrow checker—first check whether a borrow (`&T`) or restructuring the scope solves it cleanly.

## 4. Clean Shared State in Web Apps (`axum`)

**Avoid:** Global `static mut`, `lazy_static!` singletons that leak state between tests, or per-request state construction.

**Prefer:**
```rust
#[derive(Clone)]
pub struct AppState {
    pub store: Arc<RwLock<TaskStore>>,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/tasks", get(list_tasks).post(create_task))
        .with_state(state)
}
```
Putting `build_router(state)` in `src/lib.rs` lets integration tests construct fresh isolated `AppState` instances and test every route in parallel with `tower::ServiceExt::oneshot`.

## 5. Async vs Blocking Boundaries

- Inside `async fn` (Tokio), never hold a `std::sync::MutexGuard` or `std::sync::RwLockReadGuard` across an `.await` point.
  - For short in-memory state updates (no `.await` while locked): `std::sync::RwLock` / `std::sync::Mutex` is fast and idiomatic—just drop the guard before awaiting.
  - If you must hold a lock across `.await`, use `tokio::sync::RwLock` / `tokio::sync::Mutex`.
- Never run heavy CPU work or synchronous filesystem/process calls on the Tokio worker thread without `tokio::task::spawn_blocking`.

## 6. Porting Object-Oriented Hierarchies (Python / Java / C++ / TS)

- **Closed set of variants** (e.g., AST nodes, payment methods, message types): use an `enum` + `match`. Exhaustive matching catches missed cases at compile time.
- **Open polymorphism / dependency injection** (e.g., storage backends, HTTP clients for mocking): use a `trait` (`Send + Sync` when shared across async tasks) with generics or `Arc<dyn MyTrait>`.
- **Shared base-class fields**: use composition (embed a `CommonMeta` struct) instead of trying to emulate inheritance.

## 7. Porting C/C++ Safely

- Replace raw pointers and manual `malloc`/`free` with `Vec<T>`, `Box<T>`, slices (`&[T]` / `&mut [T]`), and RAII (`Drop`).
- Keep `unsafe` to **zero** unless performing genuine FFI or low-level systems work; if `unsafe` is unavoidable, isolate it behind a safe abstraction with a `// SAFETY:` comment explaining the invariant.
- Use `checked_add` / `saturating_sub` / `TryFrom` where C/C++ relied on integer wrap or narrowing casts.

## 8. Porting Python / JS Dynamic Conventions

- **Default arguments**: use `Option<T>` parameters, a `Config`/`Options` struct implementing `Default`, or builder methods.
- **Truthy/falsy checks** (`if not items:` or `if (name)`): make the condition explicit (`items.is_empty()`, `!name.trim().is_empty()`).
- **Compile regexes once**: use `std::sync::LazyLock<Regex>` (Rust 1.80+) instead of calling `Regex::new(...)` inside loops or request handlers.
- **Iterators**: prefer idiomatic iterator chains (`.iter().filter(...).map(...).collect()`) over manual index loops when clearer.
