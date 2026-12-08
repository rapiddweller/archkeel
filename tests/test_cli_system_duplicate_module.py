# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""SND-02: two parts that hold the same module name are refused by name, through the real Core.

The Core joins the parts into one namespace. A module name that two parts hold would blur their
identity scopes, so the join refuses it (`JoinRefusal::DuplicateModule`, `distinct_modules` in
`native/model/src/graph_join.rs`). The run reads UNKNOWN (exit 2): every rule is held
with the named refusal and
none reads PASS.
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


def _validate(root: Path, binary: Path, mp: pytest.MonkeyPatch) -> tuple[int, dict[str, Any]]:
    mp.setattr(core_only, "locate_core", lambda: binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(
            ["validate", "--system", "--root", str(root), "--config", ALPHA, "--json"]
        )
    return code, json.loads(output.getvalue())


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


def test_two_parts_that_hold_the_same_module_name_are_refused_by_name(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _repo(tmp_path)
    _same_module_in_beta(root)
    code, document = _validate(root, release_core, monkeypatch)
    # A refusal by name: the run is UNKNOWN (exit 2), no rule reads PASS,
    # and each held rule names the duplicate.
    assert (code, document["status"], document["exit_code"]) == (2, "UNKNOWN", 2)
    frame = document["frame"]
    assert {verdict for _, verdict in frame["rules"].values()} == {"UNKNOWN"}
    refusal = (
        'the parts of the system cannot be joined: DuplicateModule { module: "a", parts: [0, 1] }'
    )
    held = {gap["subject"]: gap["reason"] for gap in frame["gaps"] if gap["kind"] == "tree_scope"}
    assert held == {"CYCLES": refusal, "REQUIRES": refusal}
