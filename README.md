# Rustifinizer

**An end-to-end Agent Skill for architecting and porting any codebase into idiomatic, memory-safe Rust with verified behavioral parity.**

Rustifinizer gives AI coding agents (Antigravity, Claude Code, Codex, Cursor, etc.) a disciplined, research-backed workflow to take an existing repository in **any language**—Python, JavaScript/TypeScript, Go, C/C++, Java, Ruby, PHP, C#, or fullstack web apps—map its dependency graph and global ownership model, design a clean Rust architecture, port it bottom-up with dual code-test slices, and pass a strict zero-stub verification gate.

---

## Install

```bash
npx skills add Yahiaashry/rustifinizer --skill rustifinizer
```

Then ask your coding agent something like:

> "Use the rustifinizer skill to port this repository to idiomatic Rust and verify it with zero stubs left."

---

## Why Rustifinizer Exists

Asking an AI coding agent to *"rewrite this repo in Rust"* without structure usually starts strong and then breaks down:
- Translating files in arbitrary order causes cascading type/reference mismatches.
- Guessing ownership per-function in isolation creates `Rc<RefCell<_>>` webs or `.clone()` everywhere.
- Helper functions, edge cases, or HTTP routes get silently dropped, or `todo!()` stubs get left behind.
- Tests only check that code compiles instead of verifying real behavior against the original system.

Rustifinizer encodes the core patterns proven in recent repository-level Rust translation research (dependency-guided topological ordering, upfront global ownership & cycle-breaking, dual code-test porting, two-stage semantic-then-idiomatic refinement, and adversarial differential verification).

---

## How It Works

1. **Source Audit, Dependency Graph & Ground-Truth Capture (`MIGRATION_CHECKLIST.md`)** — Runs existing tests/golden scenarios when possible, maps the module/call graph and cycles, and inventories every interface, route, status code, JSON schema, config/env var, domain rule, and static asset as `- [ ]` checkboxes.
2. **Global Ownership & Architecture Blueprint (`ARCHITECTURE.md`)** — Designs crate/workspace boundaries, inward-pointing layering (pure domain core vs I/O adapters), global ownership/mutability and cycle-breaking (index/ID arenas), strict Cargo lints, and a bottom-up topological porting queue using [`references/architecture-blueprint.md`](.agents/skills/rustifinizer/references/architecture-blueprint.md) and [`references/crate-mappings.md`](.agents/skills/rustifinizer/references/crate-mappings.md).
3. **Scaffold & Core Domain Foundation** — Creates a safe target directory (never destructively overwriting source files unless asked), configures minimal Cargo features and lints, copies static assets/migrations, and gets `cargo check --workspace --all-targets` green immediately.
4. **Topologically Ordered Dual Code-Test Porting** — Ports leaf-to-entrypoint using [`references/rust-idioms.md`](.agents/skills/rustifinizer/references/rust-idioms.md), writing unit/differential tests alongside each slice, applying two-stage semantic-then-idiomatic refinement on complex logic, and checking off `MIGRATION_CHECKLIST.md` as each slice passes.
5. **Adversarial Differential Testing & Strict Verification Gate** — Actively probes edge cases, error codes, and stateful flows against original behavior, then runs [`scripts/verify_port.py`](.agents/skills/rustifinizer/scripts/verify_port.py) to enforce:
   - `cargo check --workspace --all-targets`: **PASS**
   - `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
   - `cargo test --workspace`: **PASS** (with **>0 tests executed**)
   - Remaining stubs (`todo!()`, `unimplemented!()`, `TODO`/`FIXME`) in `src/`: **0**
   - Unchecked `- [ ]` items in `MIGRATION_CHECKLIST.md`: **0**
   - Advisory metrics for `unsafe`, crate-level `#![allow(...)]`, and non-test `.unwrap()` calls.

---

## Repository Structure

```text
.agents/skills/rustifinizer/
├── SKILL.md                          # 5-phase research-backed porting workflow
├── references/
│   ├── architecture-blueprint.md     # Crate layout, layering, global ownership, cycle-breaking & template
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
