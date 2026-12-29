#!/usr/bin/env python3
"""
Deterministic verification gate for a Rustifinizer port.

Runs:
  1. cargo check --all-targets
  2. cargo clippy --all-targets -- -D warnings  (skipped gracefully if clippy is missing)
  3. cargo test
  4. Static scan of src/ for leftover stubs (todo!, unimplemented!, stub markers),
     crate-level #![allow(...)] suppressions, and non-test .unwrap() calls.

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
CFG_TEST_PATTERN = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")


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


def strip_test_modules(source: str) -> list[tuple[int, str]]:
    """Return (1-based line_no, line) excluding #[cfg(test)] mod blocks."""
    lines = source.splitlines()
    kept: list[tuple[int, str]] = []
    in_test_mod = False
    pending_cfg_test = False
    brace_depth = 0

    for idx, line in enumerate(lines, start=1):
        if not in_test_mod:
            if CFG_TEST_PATTERN.search(line):
                pending_cfg_test = True
                continue
            if pending_cfg_test:
                if "{" in line:
                    in_test_mod = True
                    brace_depth = line.count("{") - line.count("}")
                    pending_cfg_test = False
                    if brace_depth <= 0:
                        in_test_mod = False
                    continue
                if line.strip().endswith(";"):
                    pending_cfg_test = False
                    continue
            kept.append((idx, line))
        else:
            brace_depth += line.count("{") - line.count("}")
            if brace_depth <= 0:
                in_test_mod = False
    return kept


def scan_rust_sources(project_dir: Path) -> dict[str, Any]:
    stubs: list[dict[str, Any]] = []
    allow_attrs: list[dict[str, Any]] = []
    unwraps: list[dict[str, Any]] = []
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

    return {
        "files_scanned": rs_files_scanned,
        "stubs": stubs,
        "crate_allow_suppressions": allow_attrs,
        "non_test_unwraps": unwraps,
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify a Rustifinizer port (cargo check, clippy, test, and zero-stub audit)."
    )
    parser.add_argument("project_dir", type=Path, help="Path to the Rust project directory")
    parser.add_argument(
        "--allow-warnings",
        action="store_true",
        help="Do not fail clippy on warnings (still runs clippy).",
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

    check_res = run_cmd(["cargo", "check", "--all-targets"], project_dir)

    clippy_cmd = ["cargo", "clippy", "--all-targets"]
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
        test_res = run_cmd(["cargo", "test"], project_dir)
    else:
        test_res = {
            "command": "cargo test",
            "available": True,
            "passed": False,
            "returncode": -1,
            "stdout": "",
            "stderr": "Skipped because cargo check failed.",
        }

    audit = scan_rust_sources(project_dir)
    zero_stubs = len(audit["stubs"]) == 0
    overall_passed = (
        check_res["passed"]
        and clippy_res["passed"]
        and test_res["passed"]
        and zero_stubs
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
            "zero_stubs": zero_stubs,
        },
        "counts": {
            "src_files_scanned": audit["files_scanned"],
            "stubs_left": len(audit["stubs"]),
            "crate_allow_suppressions": len(audit["crate_allow_suppressions"]),
            "non_test_unwraps": len(audit["non_test_unwraps"]),
        },
        "audit": audit,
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
        print("-" * 60)
        print(f"  cargo check  : {'PASS' if check_res['passed'] else 'FAIL'}")
        clippy_label = (
            "SKIP (clippy not installed)"
            if not clippy_res["available"]
            else ("PASS" if clippy_res["passed"] else "FAIL")
        )
        print(f"  cargo clippy : {clippy_label}")
        print(f"  cargo test   : {'PASS' if test_res['passed'] else 'FAIL'}")
        print(
            f"  stubs left   : {len(audit['stubs'])} ({'PASS' if zero_stubs else 'FAIL'})"
        )
        print(
            f"  #![allow]    : {len(audit['crate_allow_suppressions'])} (advisory)"
        )
        print(
            f"  .unwrap()    : {len(audit['non_test_unwraps'])} in non-test src/ (advisory)"
        )
        print("-" * 60)
        print(f"  OVERALL      : {'PASS' if overall_passed else 'FAIL'}")

        if audit["stubs"]:
            print("\nRemaining stubs:")
            for item in audit["stubs"][:25]:
                print(f"  - {item['file']}:{item['line']} [{item['kind']}] {item['text']}")
        if not check_res["passed"] and check_res["stderr"]:
            print("\ncargo check stderr:\n" + check_res["stderr"].strip())
        elif not clippy_res["passed"] and clippy_res["stderr"]:
            print("\ncargo clippy stderr:\n" + clippy_res["stderr"].strip())
        elif not test_res["passed"]:
            out = (test_res["stdout"] + "\n" + test_res["stderr"]).strip()
            if out:
                print("\ncargo test output:\n" + out)

    return 0 if overall_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
