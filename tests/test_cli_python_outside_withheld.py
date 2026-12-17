# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1963: a script outside the scan roots that withholds symbol records is named by a gap.

The gap holds only the rules that read symbols. Each edge, layout and cycle rule keeps its verdict.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from contract_projects import PYTHON_DEFAULTS
from contract_projects import project as contract_project
from contract_tree import node
from test_cli_native_python_imports import RULE, rows, verdict

SCRIPT = "import app.service\ngetattr(app.service, 'f')\n"
EDGE_RULES = ("FORBID", "CYCLES", "ASSIGN", "EXTERNAL")
FILES = {
    "src/app/__init__.py": "",
    "src/app/client/__init__.py": "from app.service import f\n\nf()\n",
    "src/app/service/__init__.py": "def f() -> None:\n    pass\n",
}
API = [{"id": "api", "operations": [{"name": "f", "binding": "app.service:f"}]}]


def tree(root: Path, script: str | None) -> Path:
    files = {**FILES, **({"scripts/tool.py": script} if script else {})}
    forbid = {**RULE, "id": "FORBID", "kind": "forbidden_dependency", "include_type_checking": True}
    rules: list[dict[str, Any]] = [
        {**forbid, "source": "app.service", "target": "app.client"},
        {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
        {**RULE, "id": "CYCLES", "kind": "no_component_cycles"},
        {**RULE, "id": "EXTERNAL", "kind": "complete_external_scope", "source": "app"},
        {**RULE, "id": "INTERFACE", "kind": "interface_boundary"},
    ]
    grant = {"component": "service", "rationale": "Use it.", "through": ["api.f"]}
    nodes = {
        "src/app/client": node("client", requires=[grant]),
        "src/app/service": node("service", provides=API),
    }
    return contract_project(root, "python", files, rules=rules, nodes=nodes)


def test_without_a_script_each_rule_passes(release_core: Path, tmp_path: Path) -> None:
    found = rows(verdict(release_core, tree(tmp_path, None)))
    assert found == dict.fromkeys(
        (*PYTHON_DEFAULTS, *EDGE_RULES, "INTERFACE", "FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"),
        "PASS",
    )


def test_unread_outside_python_holds_the_window_inventory(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, "pass\n")
    (root / "scripts/tool.py").write_bytes(b"# coding: latin-1\n# \xe9\n")
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    assert not result["frame"]["windows"].get("WINDOWS-ACCEPTED")
    assert any(
        gap["kind"] == "collection_gap"
        and "scripts/tool.py declares encoding latin-1" in gap["reason"]
        for gap in result["frame"]["collection_gaps"]
    )


def test_outside_import_state_holds_edges_and_windows(release_core: Path, tmp_path: Path) -> None:
    result = verdict(release_core, tree(tmp_path, "import sys\nstate = sys.modules\n"))
    assert rows(result) == {
        **dict.fromkeys(PYTHON_DEFAULTS, "UNKNOWN"),
        "ASSIGN": "PASS",
        "CYCLES": "UNKNOWN",
        "EXTERNAL": "UNKNOWN",
        "FIXED-RUNTIME-LOAD": "PASS",
        "FORBID": "UNKNOWN",
        "INTERFACE": "UNKNOWN",
        "WINDOWS-ACCEPTED": "UNKNOWN",
    }
    assert not result["frame"]["windows"].get("WINDOWS-ACCEPTED")
    assert any("whole-scope hold" in gap["reason"] for gap in result["frame"]["collection_gaps"])
