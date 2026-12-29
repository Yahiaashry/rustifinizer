# Contributing to Rustifinizer

Thank you for your interest in contributing to **Rustifinizer**! We welcome improvements to the skill workflow, architecture blueprint guide, crate mappings, idiomatic Rust migration patterns, and verification checks.

---

## Repository Layout

- `.agents/skills/rustifinizer/SKILL.md` — Core 5-phase porting workflow and completion criteria.
- `.agents/skills/rustifinizer/references/architecture-blueprint.md` — Crate layout, layering, concurrency, and error boundary design guide.
- `.agents/skills/rustifinizer/references/crate-mappings.md` — Source ecosystem to idiomatic Rust crate mappings.
- `.agents/skills/rustifinizer/references/rust-idioms.md` — Concrete before/after idiomatic Rust patterns.
- `.agents/skills/rustifinizer/scripts/verify_port.py` — Zero-dependency Python 3 verification gate.

---

## Guidelines

1. **Keep `SKILL.md` concise and actionable**: Put deep reference tables, templates, and examples in `references/` so the main skill stays fast to load.
2. **Keep `scripts/verify_port.py` dependency-free**: Use only the Python 3 standard library so it works out of the box anywhere after `npx skills add`.
3. **Keep PRs focused**: One clear improvement per pull request, with a short summary of what changed and how you verified it.

---

## Code of Conduct

Be respectful, constructive, and welcoming in issues, reviews, and discussions.
