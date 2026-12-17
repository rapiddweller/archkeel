# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-482: the topology of a Python project types an import of the platform or of a library."""

import json
from pathlib import Path
from typing import Any

from contract_projects import project
from contract_tree import node
from test_cli_core_only_scan import command

FILES = {
    "src/app/__init__.py": "",
    "src/app/a/__init__.py": "import os\nimport json\nfrom app import b\nimport requests\n",
    "src/app/b/__init__.py": "from __future__ import annotations\nimport sys\n",
}


def python_project(root: Path) -> Path:
    return project(root, "python", FILES, nodes={"src/app/a": node("a"), "src/app/b": node("b")})


def topology_of(release_core: Path, tmp_path: Path) -> dict[str, Any]:
    root = python_project(tmp_path / "project")
    done = command(release_core, root, "--json", "--topology", verb="report")
    assert "no listed module" not in done.stdout + done.stderr, done.stdout
    assert done.returncode in (0, 1, 3), done.stderr
    frame = json.loads(done.stdout)["frame"]
    assert isinstance(frame["topology"], dict), done.stdout
    return frame["topology"]  # type: ignore[no-any-return]


def test_a_python_import_of_the_platform_or_a_library_is_an_external_edge(
    release_core: Path, tmp_path: Path
) -> None:
    topology = topology_of(release_core, tmp_path)
    modules = {m["name"] for m in topology["modules"]}
    rows = {(e["source"], e["target"]): e["resolution"] for e in topology["edges"]}
    assert rows[("app.a", "os")] == rows[("app.a", "json")] == "builtin"
    assert rows[("app.a", "requests")] == "external"
    assert rows[("app.b", "sys")] == "builtin"
    assert rows[("app.a", "app.b")] == "resolved"
    # Nothing is dropped: each edge that is resolved ends at a listed module.
    assert all(e["target"] in modules for e in topology["edges"] if e["resolution"] == "resolved")
    assert topology["total"]["edges"] == len(topology["edges"])


def test_the_component_edges_hold_only_the_resolved_imports(
    release_core: Path, tmp_path: Path
) -> None:
    topology = topology_of(release_core, tmp_path)
    assert [
        (e["source"], e["target"], e["resolution"], e["count"]) for e in topology["component_edges"]
    ] == [("a", "b", "resolved", 1)]
