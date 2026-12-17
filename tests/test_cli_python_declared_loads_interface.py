# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1601: a declared `loads` list is read by the interface rules, through the release core.

Consumer: a CI job that reads the row of an `interface_boundary` rule. A registry that loads its
tasks by `importlib.import_module(name)` declares the tasks in `loads`. Each loaded module that its
owner lists in `public` is a PASS; a loaded module that is not public is a FAIL; a module that the
scan does not hold is a named gap.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from contract_projects import project as contract_project
from contract_tree import node
from python_interface_plants import GRAPH
from test_cli_core_only_scan import command
from test_cli_native_python_imports import rows, verdict

SOURCE = "import importlib\n\n\ndef load(name):\n    return importlib.import_module(name)\n"
BOUNDARY = {
    "id": "BOUNDARY",
    "kind": "interface_boundary",
    "rationale": "Callers use the declared interface.",
    "provenance": ["docs/target.md"],
    "decided_by": "architect",
    "include_type_checking": True,
}


def declared(loads: list[str]) -> dict[str, Any]:
    return {
        "id": "D-LOAD",
        "module": "app.registry",
        "name": "import_module",
        "line": 5,
        "loads": loads,
        "rationale": "The registry loads the task modules.",
        "provenance": ["docs/target.md"],
    }


def build(root: Path, loads: list[str], public: list[str]) -> Path:
    """The registry `registry` loads modules of `tasks`; `tasks` publishes the ports in `public`."""
    files = {
        "src/app/__init__.py": "",
        "src/app/registry/__init__.py": SOURCE,
        "src/app/tasks/__init__.py": "",
        "src/app/tasks/a.py": "A = 1\n",
        "src/app/tasks/b.py": "B = 2\n",
        "docs/target.md": GRAPH,
    }
    grant = {"component": "tasks", "rationale": "Load them.", "through": [], "modules": public}
    nodes = {
        "src/app/registry": node("registry", requires=[grant]),
        "src/app/tasks": node("tasks", modules=public),
    }
    return contract_project(
        root,
        "python",
        files,
        rules=[BOUNDARY],
        declarations={"trojan_horse_reach": [declared(loads)]},
        nodes=nodes,
    )


def scan(root: Path, binary: Path, loads: list[str], public: list[str]) -> Any:
    return verdict(binary, build(root, loads, public))


def test_a_declared_module_below_the_public_interface_is_a_pass(
    release_core: Path, tmp_path: Path
) -> None:
    result = scan(
        tmp_path, release_core, ["app.tasks.a", "app.tasks.b"], ["app.tasks.a", "app.tasks.b"]
    )
    assert rows(result)["BOUNDARY"] == "PASS", result["frame"]["explained"]


def test_a_declared_prefix_that_covers_a_module_outside_the_interface_is_a_fail(
    release_core: Path, tmp_path: Path
) -> None:
    result = scan(tmp_path, release_core, ["app.tasks"], ["app.tasks.a"])
    assert rows(result)["BOUNDARY"] == "FAIL", result["frame"]["explained"]


def test_a_name_entry_of_a_module_is_refused_by_name(release_core: Path, tmp_path: Path) -> None:
    """Not claimed: a module that a name entry lists only in part is named and not passed. A port
    is a module path, so the entry `app.tasks.a:A` is refused where it is written."""
    root = build(tmp_path, ["app.tasks.a"], ["app.tasks.a:A"])
    done = command(release_core, root, "--json")
    assert done.returncode == 2 and "app.tasks.a:A" in done.stdout, done.stdout
    assert "frame" not in json.loads(done.stdout)


def test_a_declared_module_that_the_scan_does_not_hold_is_a_named_gap(
    release_core: Path, tmp_path: Path
) -> None:
    result = scan(tmp_path, release_core, ["app.ghost"], ["app.tasks.a"])
    kinds = {gap["kind"] for gap in result["gaps"]}
    assert "trojan_horse_reach.invalid" in kinds, kinds
    assert rows(result)["BOUNDARY"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["frame"]["rule_windows"]["BOUNDARY"]["ids"]
    assert result["status"] == "FAIL" and result["exit_code"] == 1
