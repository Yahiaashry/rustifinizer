# Rustifinizer

**An end-to-end Agent Skill for architecting and porting any codebase into idiomatic, production-quality Rust with verified behavioral parity.**

Rustifinizer gives AI coding agents (Antigravity, Claude Code, Codex, Cursor, etc.) a disciplined, repeatable workflow to take an existing repository in **any language**—Python, JavaScript/TypeScript, Go, C/C++, Java, Ruby, PHP, C#, or fullstack web apps—audit every route, function, and edge case, design a clean Rust architecture blueprint, port it incrementally, and verify the finished port with real parity tests and zero leftover stubs.

---

## Install

```bash
npx skills add Yahiaashry/rustifinizer --skill rustifinizer
```

Then ask your coding agent something like:

> "Use the rustifinizer skill to port this repository to idiomatic Rust and verify it with zero stubs left."

---

## Why Rustifinizer Exists

Asking an AI coding agent to *"rewrite this repo in Rust"* without structure usually starts strong and then goes sideways:
- Helper functions, edge cases, or HTTP routes get silently dropped.
- `todo!()` or `unimplemented!()` stubs get left behind.
- Source folder trees and dynamic-language patterns get blindly transliterated into `HashMap<String, serde_json::Value>`, `.clone()` everywhere, and `.unwrap()` chains instead of idiomatic Rust architecture.
- Tests only check that code compiles instead of verifying real behavior.

Rustifinizer enforces a clear 5-phase workflow and ships curated architecture, crate-mapping, and idiom references plus a zero-dependency verification script right inside the skill.

---

## How It Works

1. **Source Audit & Behavioral Inventory (`MIGRATION_CHECKLIST.md`)** — Reads the source repo and inventories every entry point, CLI flag, HTTP route, status code, JSON schema, config/env var, domain rule, static asset, and existing test.
2. **Idiomatic Rust Architecture Blueprint (`ARCHITECTURE.md`)** — Designs crate boundaries, inward-pointing layering (pure domain core vs I/O adapters), concurrency/state ownership, and error boundaries using [`references/architecture-blueprint.md`](.agents/skills/rustifinizer/references/architecture-blueprint.md) and [`references/crate-mappings.md`](.agents/skills/rustifinizer/references/crate-mappings.md).
3. **Scaffold & Core Domain First** — Creates a lean `Cargo.toml` with minimal feature flags, copies static assets/templates, implements core structs/enums/errors, and gets `cargo check` green immediately.
4. **Incremental Vertical-Slice Porting** — Ports module-by-module using real Rust idioms from [`references/rust-idioms.md`](.agents/skills/rustifinizer/references/rust-idioms.md), preserving exact external contracts and checking off `MIGRATION_CHECKLIST.md` as each slice passes tests.
5. **Behavioral Parity Tests & Strict Verification Gate** — Writes real unit and integration tests for happy paths, edge cases, and error responses, then runs [`scripts/verify_port.py`](.agents/skills/rustifinizer/scripts/verify_port.py) to verify:
   - `cargo check --all-targets`: **PASS**
   - `cargo clippy --all-targets -- -D warnings`: **PASS**
   - `cargo test`: **PASS**
   - Remaining stubs (`todo!()`, `unimplemented!()`, `TODO`/`FIXME` markers) in `src/`: **0**
   - Advisory report on crate-level `#![allow(...)]` suppressions and non-test `.unwrap()` calls.

---

## Repository Structure

```text
.agents/skills/rustifinizer/
├── SKILL.md                          # 5-phase porting workflow & completion criteria
├── references/
│   ├── architecture-blueprint.md     # Crate layout, layering, concurrency, error boundaries & template
│   ├── crate-mappings.md             # Language/framework -> idiomatic Rust crate mappings
│   └── rust-idioms.md                # Before/after patterns for idiomatic Rust migrations
└── scripts/
    └── verify_port.py                # Zero-dependency verification gate (Python 3 stdlib)
```

---

## Verification Script

You can also run the bundled verification script directly on any Rust port:

```bash
python3 .agents/skills/rustifinizer/scripts/verify_port.py ./path/to/rust-port
```

---

## License

MIT — see [LICENSE.md](LICENSE.md). Contributions welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
