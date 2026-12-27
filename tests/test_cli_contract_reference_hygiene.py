# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An invalid binding reference in a marker-6 contract prevents PASS (AD-466, AD-92645).

These hygiene codes run on a marker-6 tree: `reference.provenance` (a rule cites a file that is
missing, not a plain file inside the repository, or written in another form of the path),
`reference.public_owner`, `reference.public_underscore`, `reference.namespace`,
`rationale.placeholder`, `rationale.repeated`, `responsibility.missing`, `api_surface.missing` and
the named gap `contract_hygiene_not_ported` for a `compat` entry. Each defect has the same tree as
its control: the control reads PASS, the defect reads UNKNOWN with the code. Gone from the Core:
the drawn graph (`graph.count`, `graph.drift`, commit fcfa64d12). The Python import tests cover
`closed_world.observed_forbidden` for binding rules and warnings.
"""

from __future__ import annotations

import os
from pathlib import Path

import pytest
from contract_projects import project, rule
from core_support import run

from archkeel.cli import core_only

PAGE = "docs/arch.md"
FILES = {
    "src/app/__init__.py": "",
    "src/app/a/__init__.py": "x = 1\ndef _x():\n    return x\n",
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


@pytest.mark.parametrize("effect", ["warn", "enforce"])
def test_only_binding_provenance_holds_the_run(
    release_core: Path, tmp_path: Path, effect: str
) -> None:
    check = rule("R", "complete_assignment", source="app", provenance=["missing.md"], effect=effect)
    root = project(tmp_path, "python", FILES, rules=[_plain("BASE"), check])
    result = _validate(release_core, root)
    assert result["status"] == ("PASS" if effect == "warn" else "UNKNOWN")
    assert ("reference.provenance" in {gap["kind"] for gap in result["gaps"]}) == (
        effect == "enforce"
    )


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


def _node(identifier: str, **fields: object) -> dict:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own it."],
        **fields,
    }


def _plain(identifier: str, source: str = "app", **fields: object) -> dict:
    return rule(identifier, "complete_assignment", source=source, provenance=[PAGE], **fields)


def _forbid(**fields: object) -> dict:
    return rule(
        "FORBID",
        "forbidden_dependency",
        source="app.a",
        target="app.b",
        include_type_checking=True,
        provenance=[PAGE],
        **fields,
    )


HYGIENE = {
    "placeholder": (
        "rationale.placeholder",
        {"rules": [_plain("R", rationale="TODO: say why.")]},
    ),
    "repeated": (
        "rationale.repeated",
        {"rules": [_forbid(rationale="app.a does not depend on app.b.")]},
    ),
    "responsibility": (
        "responsibility.missing",
        {
            "rules": [_plain("R")],
            "nodes": {"src/app/a": _node("a", responsibilities=["TODO"], decided_by="architect")},
        },
    ),
    "namespace": (
        "reference.namespace",
        {
            "rules": [
                rule(
                    "R",
                    "forbidden_dependency",
                    source="other.x",
                    target="app.b",
                    include_type_checking=True,
                    provenance=[PAGE],
                )
            ]
        },
    ),
    "public-underscore": (
        "reference.public_underscore",
        {
            "rules": [_plain("R")],
            "nodes": {
                "src/app/a": _node(
                    "a",
                    provides=[{"id": "api", "operations": [{"name": "_x", "binding": "app.a:_x"}]}],
                )
            },
        },
    ),
    "api-surface": (
        "api_surface.missing",
        {
            "rules": [_plain("R")],
            "declarations": {"public_api": ["app.ghost:f"], "public_api_provenance": [PAGE]},
        },
    ),
    "compat": (
        "contract_hygiene_not_ported",
        {
            "rules": [_plain("R")],
            "nodes": {"src/app/a": _node("a"), "src/app/b": _node("b")},
            "declarations": {
                "compat": [{"module": "app.a", "target": "app.b", "lifetime": "permanent"}]
            },
        },
    ),
}


@pytest.mark.parametrize("name", sorted(HYGIENE))
def test_a_hygiene_defect_keeps_the_run_from_pass_and_its_control_passes(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    code, plant = HYGIENE[name]
    control = project(tmp_path / "control", "python", FILES, rules=[_plain("R")])
    assert _validate(release_core, control)["status"] == "PASS"
    root = project(
        tmp_path / "defect",
        "python",
        FILES,
        rules=plant["rules"],
        nodes=plant.get("nodes"),
        declarations=plant.get("declarations"),
    )
    envelope = _validate(release_core, root)
    assert envelope["status"] == "UNKNOWN", name
    kinds = {gap["kind"] for gap in envelope["gaps"]} | {
        gap["kind"] for gap in envelope["frame"]["collection_gaps"]
    }
    assert code in kinds, (name, sorted(kinds))


GROUPED = {
    "src/app/grp/a/__init__.py": "x = 1\n",
    "src/app/grp/b/__init__.py": "y = 1\n",
}


def _grouped_nodes(*, empty: bool) -> dict[str, dict]:
    nodes = {
        "src/app/grp": _node("grp"),
        "src/app/grp/a": _node("grp-a"),
        "src/app/grp/b": _node("grp-b"),
    }
    if empty:
        nodes["src/app/void"] = _node("void")
    return nodes


def _unscanned(release_core: Path, root: Path) -> list[str]:
    envelope = _validate(release_core, root)
    return [
        gap["reason"] for gap in envelope["gaps"] if gap["kind"] == "reference.directory_unscanned"
    ]


def _grouped(root: Path, *, empty: bool, files: dict[str, str] | None = None) -> Path:
    return project(
        root,
        "python",
        {**FILES, **GROUPED, **(files or {})},
        rules=[_plain("ASSIGN")],
        nodes=_grouped_nodes(empty=empty),
    )


def test_a_grouping_node_with_scanned_children_is_no_unscanned_directory(
    release_core: Path, tmp_path: Path
) -> None:
    assert _unscanned(release_core, _grouped(tmp_path, empty=False)) == []


def test_a_node_with_an_empty_subtree_is_the_named_gap(release_core: Path, tmp_path: Path) -> None:
    root = _grouped(tmp_path, empty=True, files={"src/app/void/NOTES.md": "none\n"})
    (reason,) = _unscanned(release_core, root)
    assert reason.endswith("The scan found no code in this contract folder or below it.")
