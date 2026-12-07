# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A reference of a marker-6 contract that does not hold keeps the run from PASS (AD-466).

Two hygiene codes remain in 5.0: `reference.provenance` (a rule cites a file that is missing, not a
plain file inside the repository, or written in another form of the path) and
`reference.public_owner` (a node publishes a module that it does not own). Each defect has the
same tree as its control: the control reads PASS, the defect reads UNKNOWN with the code. The drawn
graph, the closed-world, decision, budget, compat and inside codes of the flat contract are gone.
"""

from __future__ import annotations

import os
from pathlib import Path

import pytest
from core_support import run
from v6_projects import project, rule

from archkeel.cli import core_only

PAGE = "docs/arch.md"
FILES = {
    "src/app/__init__.py": "",
    "src/app/a/__init__.py": "x = 1\n",
    "src/app/b/__init__.py": "y = 1\n",
    PAGE: "# Architecture\n",
}


def _outside_link(root: Path) -> None:
    (root / PAGE).unlink()
    os.symlink("/etc/hosts", root / PAGE)


PROVENANCE = {
    "missing-page": (["docs/none.md"], None),
    "dot-dot-path": (["docs/../docs/arch.md"], None),
    "dot-path": (["docs/./arch.md"], None),
    "empty-segment": (["docs//arch.md"], None),
    "trailing-slash": (["docs/arch.md/"], None),
    "absolute-path": (["/etc/hosts"], None),
    "backslash-path": (["docs\\arch.md"], None),
    "outside-link": ([PAGE], _outside_link),
}


def _validate(release_core: Path, root: Path) -> dict:
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, envelope = run("validate", "--root", str(root))
    assert "frame" in envelope, envelope
    return envelope


def _tree(root: Path, provenance: list[str], nodes: dict | None = None) -> Path:
    assign = rule("ASSIGN", "complete_assignment", source="app", provenance=provenance)
    return project(root, "python", FILES, rules=[assign], nodes=nodes)


def test_the_control_reads_pass(release_core: Path, tmp_path: Path) -> None:
    envelope = _validate(release_core, _tree(tmp_path, [PAGE]))
    assert envelope["status"] == "PASS", envelope["frame"]["collection_gaps"]


@pytest.mark.parametrize("name", sorted(PROVENANCE))
def test_a_provenance_that_does_not_hold_keeps_the_run_from_pass(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    provenance, change = PROVENANCE[name]
    root = _tree(tmp_path, provenance)
    if change is not None:
        change(root)
    envelope = _validate(release_core, root)
    assert envelope["status"] == "UNKNOWN", name
    assert "reference.provenance" in [gap["kind"] for gap in envelope["gaps"]], name


def _publishes_a_module_of_the_sibling(provenance: list[str]) -> dict:
    return {
        "src/app/a": {
            "schema": "archkeel-contract-6",
            "id": "a",
            "responsibilities": ["Own a."],
            "modules": ["app.b"],
        },
        "src/app/b": {
            "schema": "archkeel-contract-6",
            "id": "b",
            "responsibilities": ["Own b."],
            "modules": ["app.b"],
        },
    }


def test_a_node_that_publishes_a_module_of_another_node_keeps_the_run_from_pass(
    release_core: Path, tmp_path: Path
) -> None:
    owned = _publishes_a_module_of_the_sibling([PAGE])
    owned["src/app/a"]["modules"] = ["app.a"]
    control = _validate(release_core, _tree(tmp_path / "control", [PAGE], owned))
    assert "reference.public_owner" not in [gap["kind"] for gap in control["gaps"]]
    envelope = _validate(
        release_core, _tree(tmp_path / "defect", [PAGE], _publishes_a_module_of_the_sibling([PAGE]))
    )
    assert envelope["status"] == "UNKNOWN"
    assert "reference.public_owner" in [gap["kind"] for gap in envelope["gaps"]]
