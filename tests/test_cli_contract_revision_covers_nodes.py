# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`contract_revision` names the whole contract tree; `contract_digest` names the root file only."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest
from core_support import run
from v6_projects import project, rule

from archkeel.cli import core_only
from archkeel.exchange import core_contract

PAGE = "docs/arch.md"
FILES = {
    "src/app/__init__.py": "",
    "src/app/a/__init__.py": "x = 1\n",
    "src/app/b/__init__.py": "y = 1\n",
    PAGE: "# Architecture\n",
}
CHILD = "src/app/a/.archkeel.json"


def _child(**fields: object) -> dict:
    return {
        "schema": "archkeel-contract-6",
        "id": "a",
        "responsibilities": ["Own it."],
        **fields,
    }


def _child_b() -> dict:
    return {**_child(), "id": "b"}


def _frame(release_core: Path, root: Path) -> dict:
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, envelope = run("validate", "--root", str(root))
    assert "frame" in envelope, envelope.get("refusal")
    return envelope["frame"]


def _digest(release_core: Path, root: Path) -> str:
    return _frame(release_core, root)["verification"]["revision"]["contract_revision"]


def _plant(root: Path, **fields: object) -> Path:
    plain = rule("ASSIGN", "complete_assignment", source="app", provenance=[PAGE])
    return project(
        root,
        "python",
        FILES,
        rules=[plain],
        nodes={"src/app/a": _child(**fields), "src/app/b": _child_b()},
    )


def _rewrite(root: Path, text: str) -> None:
    (root / CHILD).write_text(text, encoding="utf-8")


def test_the_digest_follows_the_content_of_a_child_node(release_core: Path, tmp_path: Path) -> None:
    root = _plant(tmp_path / "p")
    base = _digest(release_core, root)
    document = json.loads((root / CHILD).read_text())
    assert _digest(release_core, root) == base, "the same content gives the same digest"
    for name, change in {
        "responsibility": {"responsibilities": ["Own something else."]},
        "grant": {
            "requires": [
                {"component": "b", "rationale": "Use it.", "through": [], "modules": ["app.b"]}
            ]
        },
        "operation": {
            "provides": [{"id": "api", "operations": [{"name": "x", "binding": "app.a:x"}]}]
        },
    }.items():
        _rewrite(root, json.dumps({**document, **change}))
        assert _digest(release_core, root) != base, f"a changed {name} must change the digest"
        _rewrite(root, json.dumps(document))
        assert _digest(release_core, root) == base, "the original content has the original digest"


LAYOUT = ".archkeel.layout.json"


def _writer_tree_revision(
    release_core: Path, root: Path, capsys: pytest.CaptureFixture[str]
) -> str:
    """The Writer's revision is `tree:layout`: the tree part is the architecture revision."""
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_contract, "locate_core", lambda: release_core)
        assert core_contract.run(["revision", "--root", str(root)]) == 0
    tree, _, layout = str(json.loads(capsys.readouterr().out)["revision"]).partition(":")
    assert layout, "the Writer revision names the layout after the tree"
    return tree


def test_the_layout_file_is_not_part_of_the_architecture_revision(
    release_core: Path, tmp_path: Path
) -> None:
    root = _plant(tmp_path / "p")
    base = _digest(release_core, root)
    (root / LAYOUT).write_text('{"nodes": {"a": [1, 2]}}', encoding="utf-8")
    assert _digest(release_core, root) == base, "a placement change is no contract change"


def test_the_frame_and_the_writer_name_one_architecture_revision(
    release_core: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    root = _plant(tmp_path / "p")
    frame_revision = _digest(release_core, root)
    assert len(frame_revision) == 64, "the complete revision, not a prefix"
    assert _writer_tree_revision(release_core, root, capsys) == frame_revision
    (root / LAYOUT).write_text('{"nodes": {"a": [1, 2]}}', encoding="utf-8")
    assert _writer_tree_revision(release_core, root, capsys) == frame_revision
    document = json.loads((root / CHILD).read_text())
    _rewrite(root, json.dumps({**document, "responsibilities": ["Own something else."]}))
    changed = _digest(release_core, root)
    assert changed != frame_revision
    assert _writer_tree_revision(release_core, root, capsys) == changed


def test_each_name_has_one_meaning_in_a_real_frame(
    release_core: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    root = _plant(tmp_path / "p")
    frame = _frame(release_core, root)
    # Identity 1: the root FILE. It does not move when a child node changes.
    file_digest = hashlib.sha256((root / ".archkeel.json").read_bytes()).hexdigest()
    assert frame["contract_digest"] == file_digest
    # Identity 2: the TREE, once at the top and once in the verification, under the same name.
    tree = frame["contract_revision"]
    assert tree != file_digest
    assert tree == _writer_tree_revision(release_core, root, capsys)
    revision = frame["verification"]["revision"]
    assert revision["contract_revision"] == tree
    # The verification names no file digest: `contract_digest` is not a second name for the tree.
    assert "contract_digest" not in revision
    document = json.loads((root / CHILD).read_text())
    _rewrite(root, json.dumps({**document, "responsibilities": ["Own something else."]}))
    moved = _frame(release_core, root)
    assert moved["contract_digest"] == file_digest, "a child edit leaves the file digest"
    assert moved["contract_revision"] != tree
