# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Helpers of the tests of `tools/self_check_gate.py`: real result files and the tool process."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

from contract_tree import node, write_tree

ROOT = Path(__file__).parents[1]
FIXTURES = Path(__file__).parent / "selfcheck_fixtures"
TOOL = ROOT / "tools/self_check_gate.py"
RULE = "CONSTRUCT-NO-ANY"


def real(name: str) -> dict[str, Any]:
    return json.loads((FIXTURES / name).read_text(encoding="utf-8"))


def save(tmp_path: Path, name: str, result: dict[str, Any] | str) -> str:
    path = tmp_path / name
    path.write_text(result if isinstance(result, str) else json.dumps(result), encoding="utf-8")
    return str(path)


def gate(path: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(TOOL), path],
        capture_output=True,
        text=True,
        timeout=60,
    )


def write_gate_project(root: Path) -> None:
    """The gate checks the real project identity before and after the simulated report."""
    for name in ("tools/self_check_gate.py", "tools/self_scan_cache.py", "tools/system_parts.py"):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_bytes((ROOT / name).read_bytes())
    write_tree(root, node("archkeel"), {"src/engine": node("core")})
    (root / ".gitignore").write_text("__pycache__/\ntest-artifacts/\nrun/\n")
    (root / "src/engine/lib.rs").write_text("// one\n")
    (root / "src/engine/archkeel.toml").write_text(
        '[scan]\nroot = "../.."\nlanguage = "rust"\nroots = ["src/engine"]\nnamespace = "app"\n'
    )


def fake_live_gate(path: Path) -> None:
    """Run the real gate with the test command in place of the CLI."""
    path.write_text(
        "import importlib.util, os, subprocess, sys\n"
        "sys.path.insert(0, 'tools')\n"
        "spec = importlib.util.spec_from_file_location('test_gate', 'tools/self_check_gate.py')\n"
        "gate = importlib.util.module_from_spec(spec)\n"
        "spec.loader.exec_module(gate)\n"
        "def run(args):\n"
        "    done = subprocess.run([os.environ['FAKE_UV'], 'run', '--locked', 'archkeel', *args],"
        " capture_output=True, text=True)\n"
        "    print(done.stdout, end='')\n"
        "    return done.returncode\n"
        "gate.run = run\n"
        "sys.exit(gate.main(sys.argv[1:]))\n"
    )


def worse(status: str, result: dict[str, Any]) -> None:
    result["frame"]["rules"][RULE][1] = status


def violation(result: dict[str, Any], count: int = 1) -> None:
    worse("FAIL", result)
    row = {"source": "a", "target": "b", "cause": "forbidden", "evidence": []}
    result["frame"]["details"] = {RULE: [{**row, "source": f"s{i}"} for i in range(count)]}
    result["frame"]["violations"] = {RULE: count}
    result["exit_code"] = 1
