# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""SND-02: two parts that hold the same module name are refused by name, through the real Core.

The Core joins the parts into one namespace. A module name that two parts hold would blur their
identity scopes, so the join refuses it (`JoinRefusal::DuplicateModule`, `distinct_modules` in
`src/engine/model/src/graph_join.rs`). The refusal holds every rule open. An independent
file size violation still gives FAIL.
"""

from __future__ import annotations

import contextlib
import io
import json
import re
import shutil
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree

from archkeel.cli import core_only

FIXTURES = Path(__file__).parents[1] / "fixtures"
ALPHA = "alpha/src/a/archkeel.toml"


def _repo(tmp_path: Path) -> Path:
    root = tmp_path / "system"
    shutil.copytree(FIXTURES / "U-two-parts", root)
    for config in root.rglob("archkeel.toml"):
        config.write_text(re.sub(r"^contract\s*=.*\n", "", config.read_text(), flags=re.M))
    commit_tree(root)
    return root


def _validate(
    root: Path, binary: Path, mp: pytest.MonkeyPatch, verb: str = "validate", *flags: str
) -> tuple[int, dict[str, Any]]:
    mp.setattr(core_only, "locate_core", lambda: binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(
            [verb, "--system", "--root", str(root), "--config", ALPHA, "--json", *flags]
        )
    return code, json.loads(output.getvalue())


# Include the independent file selection alongside rules that need the joined graph.
CLASSES = [
    {
        "id": "SIZE",
        "kind": "limit",
        "metric": "physical_lines",
        "unit": "file",
        "source": {"include": ["alpha/**/*.py", "beta/**/*.py"]},
    },
    {"id": "ASSIGN", "kind": "complete_assignment", "source": "a"},
    {
        "id": "FORBID",
        "kind": "forbidden_dependency",
        "source": "b",
        "target": "a",
        "include_type_checking": False,
    },
    {"id": "EXTSCOPE", "kind": "complete_external_scope", "source": "a"},
    {
        "id": "EXTDEP",
        "kind": "external_dependency_scope",
        "dependency": "requests",
        "allowed_sources": ["a"],
    },
    {
        "id": "SIBLING",
        "kind": "sibling_isolation",
        "members": ["alpha", "beta"],
        "include_type_checking": False,
    },
    {"id": "UNUSED", "kind": "unused_public", "source": "a"},
    {"id": "IFACE", "kind": "interface_boundary", "include_type_checking": False},
    {"id": "LAYERS", "kind": "layer_order", "layers": ["alpha", "beta"]},
]


def _with_every_class(root: Path, limit: int) -> None:
    node = root / ".archkeel.json"
    document = json.loads(node.read_text())
    for spec in CLASSES:
        rule = dict(spec, rationale="Plant.", provenance=["docs/target.md"], decided_by="architect")
        if rule["kind"] == "limit":
            rule["max"] = limit
        document["rules"].append(rule)
    node.write_text(json.dumps(document))
    commit_tree(root)


def _same_module_in_beta(root: Path) -> None:
    """Move the beta part to the namespace `a`: it then holds the module `a.x` of the alpha part."""
    shutil.move(root / "beta/src/b", root / "beta/src/a")
    (root / "beta/src/a/y.py").rename(root / "beta/src/a/x.py")
    (root / "beta/src/a/x.py").write_text("def run():\n    return 2\n")
    (root / "beta/src/a/archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["beta/src"]\nnamespace = "a"\n'
    )
    node = root / "beta/src/a/.archkeel.json"
    document = json.loads(node.read_text())
    document.pop("requires")
    node.write_text(json.dumps(document))
    commit_tree(root)


def test_two_parts_with_distinct_module_names_run_and_the_edge_resolves(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path)
    code, document = _validate(root, release_core, monkeypatch)
    assert (code, document["status"]) == (0, "PASS"), document.get("refusal")
    assert [row["part"] for row in document["frame"]["coverage"]] == ["alpha", "beta"]
    # The import `b.y -> a.x` is an edge of the joined run: without its grant the run fails on it.
    node = root / "beta/src/b/.archkeel.json"
    beta = json.loads(node.read_text())
    beta.pop("requires")
    node.write_text(json.dumps(beta))
    commit_tree(root)
    code, document = _validate(root, release_core, monkeypatch)
    assert (code, document["status"]) == (1, "FAIL")
    rows = document["frame"]["details"]["REQUIRES"]
    assert [(row["source"], row["target"]) for row in rows] == [("b.y", "a.x")]


@pytest.mark.parametrize(("limit", "status", "exit_code"), [(2, "UNKNOWN", 3), (1, "FAIL", 1)])
def test_two_parts_that_hold_the_same_module_name_are_refused_by_name(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    limit: int,
    status: str,
    exit_code: int,
) -> None:
    root = _repo(tmp_path)
    _same_module_in_beta(root)
    _with_every_class(root, limit)
    code, document = _validate(root, release_core, monkeypatch, "report", "--topology")
    assert (code, document["status"], document["exit_code"]) == (exit_code, status, exit_code)
    frame = document["frame"]
    assert frame["status"] == status
    assert frame["file_sizes"]["SIZE"]["lines"]["beta/src/a/x.py"] == 2
    assert all(
        verdict == "UNKNOWN" for key, (_, verdict) in frame["rules"].items() if key != "SIZE"
    )
    # (1) The refusal names the module and each part that holds it, by namespace and scan roots.
    refusal = (
        "the parts of the system cannot be joined: "
        'DuplicateModule: the module "a" is held by 2 parts: '
        'namespace ["a"] with scan roots ["alpha/src"]; '
        'namespace ["a"] with scan roots ["beta/src"]'
    )
    gaps = frame["gaps"]
    held = {gap["subject"]: gap["reason"] for gap in gaps if gap["kind"] == "tree_scope"}
    assert [hold["reason"] for hold in frame["rule_holds"]["SIZE"]] == [refusal]
    expected = {"CYCLES", "REQUIRES", *(rule["id"] for rule in CLASSES)}
    if status == "FAIL":
        expected.remove("SIZE")
        assert frame["rules"]["SIZE"] == ["limit", "FAIL"]
        assert {row["source"]: row["value"] for row in frame["details"]["SIZE"]} == {
            "alpha/src/a/x.py": 2,
            "beta/src/a/x.py": 2,
        }
    else:
        assert "SIZE" not in frame["rules"]
        assert "SIZE" not in frame["details"]
    assert set(held) == expected
    assert set(held.values()) == {refusal}
    # (2) The topology of the ambiguous join is empty and says that it is incomplete.
    topology = frame["topology"]
    assert topology["complete"] is False and topology["gaps"]
    assert {key: topology["total"][key] for key in ("components", "modules", "edges")} == {
        "components": 0,
        "modules": 0,
        "edges": 0,
    }
    assert topology["modules"] == topology["edges"] == topology["components"] == []
    text = io.StringIO()
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    with contextlib.redirect_stdout(text):
        core_only.run(["validate", "--system", "--root", str(root), "--config", ALPHA, "--text"])
    assert 'the module "a" is held by 2 parts' in text.getvalue(), text.getvalue()


@pytest.mark.parametrize(
    ("lines", "effect", "status", "code"),
    [
        (400, "enforce", "UNKNOWN", 3),
        (450, "enforce", "UNKNOWN", 3),
        (501, "enforce", "FAIL", 1),
        (500, "warn", "UNKNOWN", 3),
        (600, "warn", "UNKNOWN", 3),
        (600, "measure", "UNKNOWN", 3),
    ],
)
def test_failed_join_proves_only_a_binding_global_excess(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    lines: int,
    effect: str,
    status: str,
    code: int,
) -> None:
    root = _repo(tmp_path)
    _same_module_in_beta(root)
    path = "beta/src/a/x.py"
    (root / path).write_text("# line\n" * lines)
    node = root / ".archkeel.json"
    document = json.loads(node.read_text())
    rule: dict[str, Any] = {
        "id": "SIZE",
        "kind": "limit",
        "metric": "physical_lines",
        "unit": "file",
        "source": {"include": [path]},
        "max": 500,
        "effect": effect,
        "rationale": "Limit physical lines.",
        "provenance": ["docs/target.md"],
        "decided_by": "architect",
    }
    if effect == "enforce":
        rule["applications"] = [{"scope": {"module": "a.x"}, "max": 400}]
    document["rules"].append(rule)
    node.write_text(json.dumps(document))
    commit_tree(root)

    actual, result = _validate(root, release_core, monkeypatch)
    assert (actual, result["status"]) == (code, status)
    frame = result["frame"]
    assert frame["file_sizes"]["SIZE"]["lines"] == {path: lines}
    if effect != "enforce":
        assert "DuplicateModule" in frame["engineering_unavailable"]["reason"]
        assert not frame.get("engineering")
        assert "SIZE" not in frame.get("rule_holds", {})
        assert all(gap["subject"] != "SIZE" for gap in frame["gaps"])
    else:
        assert "DuplicateModule" in frame["rule_holds"]["SIZE"][0]["reason"]
    if status == "FAIL":
        assert frame["rules"]["SIZE"] == ["limit", "FAIL"]
        (finding,) = frame["details"]["SIZE"]
        assert (finding["max"], finding["limit_scope"]) == (500, "global")
    else:
        assert "SIZE" not in frame["rules"]
        assert "SIZE" not in frame["details"]
