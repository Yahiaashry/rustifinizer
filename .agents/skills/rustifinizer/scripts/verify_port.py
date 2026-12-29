#!/usr/bin/env python3
"""
Deterministic verification gate for a Rustifinizer port.

Runs:
  1. cargo check --workspace --all-targets
  2. cargo clippy --workspace --all-targets -- -D warnings  (skipped if clippy is missing)
  3. cargo test --workspace  (enforces >0 tests executed unless --allow-zero-tests)
  4. Static audit of src/ (non-test code) for:
     - Hard-fail stubs: todo!(), unimplemented!(), panic!("...not implemented..."), // TODO / // FIXME
     - Advisory metrics: unsafe blocks/fns, crate-level #![allow(...)], and non-test .unwrap() calls
  5. MIGRATION_CHECKLIST.md check (if present): fails if unchecked `- [ ]` items remain.

Zero external dependencies (Python 3 standard library only).
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

STUB_PATTERNS = [
    ("todo!()", re.compile(r"\btodo!\s*\(")),
    ("unimplemented!()", re.compile(r"\bunimplemented!\s*\(")),
    (
        "not-implemented panic",
        re.compile(r"""\bpanic!\s*\(\s*"[^"]*not\s+implemented""", re.IGNORECASE),
    ),
    ("TODO/FIXME stub", re.compile(r"//\s*(?:TODO|FIXME)\b")),
]

ALLOW_ATTR_PATTERN = re.compile(r"#!\s*\[\s*allow\s*\([^)]*\)\s*\]")
UNWRAP_PATTERN = re.compile(r"\.unwrap\s*\(\s*\)")
UNSAFE_PATTERN = re.compile(r"\bunsafe\s*(?:\{|fn\b|impl\b|trait\b)")
CFG_TEST_PATTERN = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
ATTR_LINE_PATTERN = re.compile(r"^\s*#\[.*\]\s*$")
TEST_RESULT_PATTERN = re.compile(
    r"test result:\s+\w+\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored"
)
UNCHECKED_ITEM_PATTERN = re.compile(r"^\s*-\s*\[\s\]\s+(.+)$")


def run_cmd(cmd: list[str], cwd: Path) -> dict[str, Any]:
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd),
            capture_output=True,
            text=True,
            check=False,
        )
        return {
            "command": " ".join(cmd),
            "available": True,
            "passed": proc.returncode == 0,
            "returncode": proc.returncode,
            "stdout": proc.stdout,
            "stderr": proc.stderr,
        }
    except FileNotFoundError as exc:
        return {
            "command": " ".join(cmd),
            "available": False,
            "passed": False,
            "returncode": -1,
            "stdout": "",
            "stderr": str(exc),
        }


def parse_test_counts(output: str) -> dict[str, int]:
    passed = 0
    failed = 0
    ignored = 0
    for match in TEST_RESULT_PATTERN.finditer(output):
        passed += int(match.group(1))
        failed += int(match.group(2))
        ignored += int(match.group(3))
    return {"passed": passed, "failed": failed, "ignored": ignored}


def strip_test_modules(source: str) -> list[tuple[int, str]]:
    """Return (1-based line_no, line) excluding #[cfg(test)] items/modules."""
    lines = source.splitlines()
    kept: list[tuple[int, str]] = []
    in_test_block = False
    pending_cfg_test = False
    brace_depth = 0

    for idx, line in enumerate(lines, start=1):
        stripped = line.strip()
        if not in_test_block:
            if CFG_TEST_PATTERN.search(line):
                pending_cfg_test = True
                continue
            if pending_cfg_test:
                # Skip stacked attributes, blank lines, and comments between #[cfg(test)] and item
                if (
                    not stripped
                    or stripped.startswith("//")
                    or ATTR_LINE_PATTERN.match(line)
                ):
                    continue
                if "{" in line:
                    in_test_block = True
                    brace_depth = line.count("{") - line.count("}")
                    pending_cfg_test = False
                    if brace_depth <= 0:
                        in_test_block = False
                    continue
                if stripped.endswith(";"):
                    # e.g., #[cfg(test)] mod tests; or use ...;
                    pending_cfg_test = False
                    continue
                # Multi-line signature before opening brace; keep pending
                continue
            kept.append((idx, line))
        else:
            brace_depth += line.count("{") - line.count("}")
            if brace_depth <= 0:
                in_test_block = False
    return kept


def scan_rust_sources(project_dir: Path) -> dict[str, Any]:
    stubs: list[dict[str, Any]] = []
    allow_attrs: list[dict[str, Any]] = []
    unwraps: list[dict[str, Any]] = []
    unsafes: list[dict[str, Any]] = []
    rs_files_scanned = 0

    for path in sorted(project_dir.rglob("*.rs")):
        rel_parts = path.relative_to(project_dir).parts
        if "target" in rel_parts or "tests" in rel_parts or "benches" in rel_parts:
            continue
        if "src" not in rel_parts:
            continue

        rs_files_scanned += 1
        rel_str = path.relative_to(project_dir).as_posix()
        try:
            content = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue

        for line_no, line in strip_test_modules(content):
            for label, pattern in STUB_PATTERNS:
                if pattern.search(line):
                    stubs.append(
                        {
                            "file": rel_str,
                            "line": line_no,
                            "kind": label,
                            "text": line.strip(),
                        }
                    )
            if ALLOW_ATTR_PATTERN.search(line):
                allow_attrs.append(
                    {"file": rel_str, "line": line_no, "text": line.strip()}
                )
            if UNWRAP_PATTERN.search(line):
                unwraps.append(
                    {"file": rel_str, "line": line_no, "text": line.strip()}
                )
            if UNSAFE_PATTERN.search(line):
                unsafes.append(
                    {"file": rel_str, "line": line_no, "text": line.strip()}
                )

    return {
        "files_scanned": rs_files_scanned,
        "stubs": stubs,
        "crate_allow_suppressions": allow_attrs,
        "non_test_unwraps": unwraps,
        "unsafe_occurrences": unsafes,
    }


def scan_migration_checklist(project_dir: Path) -> dict[str, Any]:
    checklist_path = project_dir / "MIGRATION_CHECKLIST.md"
    if not checklist_path.is_file():
        return {"present": False, "unchecked": []}

    unchecked: list[dict[str, Any]] = []
    content = checklist_path.read_text(encoding="utf-8", errors="replace")
    for line_no, line in enumerate(content.splitlines(), start=1):
        match = UNCHECKED_ITEM_PATTERN.match(line)
        if match:
            unchecked.append({"line": line_no, "item": match.group(1).strip()})
    return {"present": True, "unchecked": unchecked}


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify a Rustifinizer port (cargo check, clippy, test, checklist, and zero-stub audit)."
    )
    parser.add_argument("project_dir", type=Path, help="Path to the Rust project directory")
    parser.add_argument(
        "--allow-warnings",
        action="store_true",
        help="Do not fail clippy on warnings (still runs clippy).",
    )
    parser.add_argument(
        "--allow-zero-tests",
        action="store_true",
        help="Do not fail when cargo test executes 0 tests.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON report.",
    )
    args = parser.parse_args()

    project_dir = args.project_dir.resolve()
    if not (project_dir / "Cargo.toml").is_file():
        msg = f"No Cargo.toml found in {project_dir}"
        if args.json:
            print(json.dumps({"passed": False, "error": msg}, indent=2))
        else:
            print(f"ERROR: {msg}", file=sys.stderr)
        return 2

    check_res = run_cmd(
        ["cargo", "check", "--workspace", "--all-targets"], project_dir
    )

    clippy_cmd = ["cargo", "clippy", "--workspace", "--all-targets"]
    if not args.allow_warnings:
        clippy_cmd += ["--", "-D", "warnings"]
    clippy_res = run_cmd(clippy_cmd, project_dir)
    if (
        not clippy_res["passed"]
        and "no such command: `clippy`" in clippy_res["stderr"]
    ):
        clippy_res["available"] = False
        clippy_res["passed"] = True

    if check_res["passed"]:
        test_res = run_cmd(["cargo", "test", "--workspace"], project_dir)
    else:
        test_res = {
            "command": "cargo test --workspace",
            "available": True,
            "passed": False,
            "returncode": -1,
            "stdout": "",
            "stderr": "Skipped because cargo check failed.",
        }

    test_counts = parse_test_counts(test_res["stdout"] + "\n" + test_res["stderr"])
    has_real_tests = args.allow_zero_tests or (test_counts["passed"] > 0)

    audit = scan_rust_sources(project_dir)
    checklist = scan_migration_checklist(project_dir)
    zero_stubs = len(audit["stubs"]) == 0
    checklist_complete = len(checklist["unchecked"]) == 0

    overall_passed = (
        check_res["passed"]
        and clippy_res["passed"]
        and test_res["passed"]
        and has_real_tests
        and zero_stubs
        and checklist_complete
    )

    report = {
        "project_dir": str(project_dir),
        "passed": overall_passed,
        "checks": {
            "cargo_check": check_res["passed"],
            "cargo_clippy": (
                "SKIPPED (not installed)"
                if not clippy_res["available"]
                else clippy_res["passed"]
            ),
            "cargo_test": test_res["passed"],
            "tests_executed_nonzero": has_real_tests,
            "zero_stubs": zero_stubs,
            "checklist_complete": checklist_complete,
        },
        "counts": {
            "src_files_scanned": audit["files_scanned"],
            "tests_passed": test_counts["passed"],
            "tests_failed": test_counts["failed"],
            "tests_ignored": test_counts["ignored"],
            "stubs_left": len(audit["stubs"]),
            "unchecked_checklist_items": len(checklist["unchecked"]),
            "crate_allow_suppressions": len(audit["crate_allow_suppressions"]),
            "non_test_unwraps": len(audit["non_test_unwraps"]),
            "unsafe_occurrences": len(audit["unsafe_occurrences"]),
        },
        "audit": audit,
        "checklist": checklist,
        "details": {
            "cargo_check": check_res,
            "cargo_clippy": clippy_res,
            "cargo_test": test_res,
        },
    }

    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"Rustifinizer Port Verification: {project_dir}")
        print("-" * 64)
        print(f"  cargo check     : {'PASS' if check_res['passed'] else 'FAIL'}")
        clippy_label = (
            "SKIP (clippy not installed)"
            if not clippy_res["available"]
            else ("PASS" if clippy_res["passed"] else "FAIL")
        )
        print(f"  cargo clippy    : {clippy_label}")
        print(
            f"  cargo test      : {'PASS' if test_res['passed'] else 'FAIL'} "
            f"({test_counts['passed']} passed, {test_counts['failed']} failed, {test_counts['ignored']} ignored)"
        )
        if test_res["passed"] and not has_real_tests:
            print("  test coverage   : FAIL (0 tests executed; write behavioral parity tests)")
        print(
            f"  stubs left      : {len(audit['stubs'])} ({'PASS' if zero_stubs else 'FAIL'})"
        )
        if checklist["present"]:
            print(
                f"  checklist left  : {len(checklist['unchecked'])} unchecked "
                f"({'PASS' if checklist_complete else 'FAIL'})"
            )
        print(
            f"  #![allow]       : {len(audit['crate_allow_suppressions'])} (advisory)"
        )
        print(
            f"  .unwrap()       : {len(audit['non_test_unwraps'])} in non-test src/ (advisory)"
        )
        print(
            f"  unsafe          : {len(audit['unsafe_occurrences'])} in non-test src/ (advisory)"
        )
        print("-" * 64)
        print(f"  OVERALL         : {'PASS' if overall_passed else 'FAIL'}")

        if audit["stubs"]:
            print("\nRemaining stubs:")
            for item in audit["stubs"][:25]:
                print(f"  - {item['file']}:{item['line']} [{item['kind']}] {item['text']}")
        if checklist["unchecked"]:
            print("\nUnchecked MIGRATION_CHECKLIST.md items:")
            for item in checklist["unchecked"][:25]:
                print(f"  - line {item['line']}: {item['item']}")
        if not check_res["passed"] and check_res["stderr"]:
            print("\ncargo check stderr:\n" + check_res["stderr"].strip())
        if not clippy_res["passed"] and clippy_res["stderr"]:
            print("\ncargo clippy stderr:\n" + clippy_res["stderr"].strip())
        if check_res["passed"] and not test_res["passed"]:
            out = (test_res["stdout"] + "\n" + test_res["stderr"]).strip()
            if out:
                print("\ncargo test output:\n" + out)

    return 0 if overall_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
