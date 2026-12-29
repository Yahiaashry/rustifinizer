# Idiomatic Rust Crate Mappings

Use this reference during Phase 2 (`ARCHITECTURE.md`) to pick standard, actively maintained Rust crates instead of reinventing infrastructure or pulling in outdated packages. Always prefer `std` when it already solves the problem cleanly.

## Web Servers & APIs

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| Flask, FastAPI, Django REST, Express, Fastify, Hono, Gin, Echo, Chi, Spring Web, ASP.NET Core | `axum` + `tokio` + `tower-http` | Default choice for HTTP APIs and fullstack apps. Use `tower_http::services::ServeDir` for static files and `CorsLayer` / `TraceLayer` for middleware. |
| High-throughput / existing Actix preference | `actix-web` | Good alternative if explicitly requested. |
| GraphQL (`graphene`, `apollo-server`, `gqlgen`) | `async-graphql` + `async-graphql-axum` | Schema-first or code-first GraphQL. |
| gRPC (`grpcio`, `@grpc/grpc-js`, `google.golang.org/grpc`) | `tonic` + `prost` | Compile `.proto` files in `build.rs` with `tonic-build`. |
| WebSockets (`ws`, `socket.io`, `websockets`, `gorilla/websocket`) | `axum::extract::ws` or `tokio-tungstenite` | Built into `axum` with the `ws` feature. |
| HTML Templates (Jinja2, Handlebars, EJS, Go `html/template`) | `minijinja` (Jinja2-compatible) or `askama` (compile-time checked) | Prefer `minijinja` when porting Jinja2/Flask templates directly. |

## HTTP Clients

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| `requests`, `httpx`, `axios`, `fetch`, `got`, `net/http`, `libcurl` | `reqwest` (with `json` feature; `rustls-tls` to avoid OpenSSL build issues) | Supports both async (`tokio`) and blocking (`blocking` feature). |
| Minimal sync-only HTTP client | `ureq` | Lightweight alternative when you do not need `tokio`. |

## Serialization, Validation & Data Formats

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| `json`, `pydantic`, `zod`, `encoding/json`, `nlohmann/json`, `jackson` | `serde` (`derive` feature) + `serde_json` | Use `#[serde(rename_all = "camelCase")]`, `#[serde(default)]`, and typed `enum`s. |
| Schema/field validation (`pydantic` validators, `zod`, `class-validator`) | Domain newtypes (`TryFrom`) or `validator` | Prefer validated domain newtypes for core invariants; use `validator` for declarative request DTO rules. |
| YAML (`PyYAML`, `js-yaml`) | `serde_yaml_ng` or `serde_yml` | Avoid unmaintained `serde_yaml` on new projects. |
| TOML (`tomllib`, `toml`) | `toml` | Integrates directly with `serde`. |
| CSV (`csv`, `papaparse`) | `csv` | Fast streaming reader/writer with `serde` support. |
| Binary / Protobuf / MessagePack | `prost`, `rmp-serde`, `bincode` | Pick the exact wire format used by the source system. |

## Databases, Queues & Persistence

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| SQLAlchemy, Prisma, TypeORM, GORM, `psycopg2`, `pg`, `database/sql` | `sqlx` (async SQL with compile-time or runtime queries) | Default for PostgreSQL, MySQL, and SQLite. |
| Embedded SQLite (sync / CLI apps) | `rusqlite` (`bundled` feature) | Simple, fast, zero external runtime deps. |
| Full ORM preference | `sea-orm` (async) or `diesel` (sync) | Use when the app heavily relies on dynamic ORM query builders. |
| Redis (`redis-py`, `ioredis`, `go-redis`) | `redis` (`tokio-comp` feature) | Async connection manager included. |
| MongoDB | `mongodb` | Official async Rust driver. |
| Background jobs / cron (`celery`, `bullmq`, `APScheduler`, `cron`) | `tokio::time::interval` / `tokio-cron-scheduler` / `apalis` | Use simple `tokio` tasks for lightweight loops; `apalis` for persistent Redis/Postgres/SQLite job queues. |

## CLI & Configuration

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| `argparse`, `click`, `typer`, `commander`, `yargs`, `cobra`, `flag`, `CLI11` | `clap` (`derive` feature) | Clean declarative structs/enums for flags and subcommands. |
| `python-dotenv`, `dotenv`, `viper` | `dotenvy` + `figment` (or `config`) | For simple apps, `std::env::var` + `dotenvy` is enough. |
| Interactive prompts / progress bars / terminal color | `dialoguer`, `indicatif`, `owo-colors` | Keep CLI UX parity when porting developer tools. |

## Errors, Logging & Observability

| Source Ecosystem | Idiomatic Rust | Notes |
| --- | --- | --- |
| Custom exception hierarchies / typed errors | `thiserror` | Use in libraries and domain modules for structured error enums. |
| Top-level app/CLI error propagation | `anyhow` | Use in `main.rs` and CLI glue; add context with `.context(...)`. |
| `logging`, `structlog`, `pino`, `winston`, `slog`, `zap`, `spdlog` | `tracing` + `tracing-subscriber` (`env-filter` feature) | Structured, async-aware logging and spans. |

## Common Utilities

| Domain | Source Ecosystem | Idiomatic Rust |
| --- | --- | --- |
| Async runtime | `asyncio`, Node event loop, goroutines | `tokio` (`macros`, `rt-multi-thread`, `signal`) |
| Parallelism / data parallel | `multiprocessing`, OpenMP, worker threads | `rayon` (CPU-bound iterators) or `std::thread` |
| Date & time | `datetime`, `dayjs`, `luxon`, `time` | `chrono` or `jiff` (or `time`) |
| Regex | `re`, JS `RegExp`, `regexp`, `std::regex` | `regex` (compile once with `std::sync::LazyLock`) |
| UUID | `uuid`, `crypto.randomUUID` | `uuid` (`v4`, `serde` features) |
| Randomness | `random`, `Math.random`, `math/rand` | `rand` |
| Hashing / Crypto / JWT | `hashlib`, `bcrypt`, `argon2`, `jsonwebtoken` | `sha2`, `argon2`, `jsonwebtoken`, `hmac` |
| File walking / globbing | `os.walk`, `glob`, `fast-glob` | `walkdir`, `ignore`, `globset` |
| Property / fuzz testing | `hypothesis`, `fast-check`, `rapid` | `proptest` (as `[dev-dependencies]`) |
| Temporary files in tests | `tempfile`, `tmp` | `tempfile` (as `[dev-dependencies]`) |
| CLI testing | `pytest` + `subprocess` | `assert_cmd` + `predicates` (as `[dev-dependencies]`) |
| HTTP mocking in tests | `responses`, `nock`, `httptest` | `wiremock` or `tower::ServiceExt::oneshot` |

## Edition & Feature-Flag Hygiene

- Pick `edition = "2024"` if `rustc --version` is `1.85+`; otherwise use `edition = "2021"`.
- Never enable `tokio = { version = "1", features = ["full"] }` when you only need `["macros", "rt-multi-thread"]`—minimal features compile much faster.
- Keep test-only crates (`tempfile`, `proptest`, `wiremock`, `tower`, `http-body-util`, `assert_cmd`) under `[dev-dependencies]`.
