# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-522: the parts of the system are the directories of the contract tree that hold an
`archkeel.toml` and a node. Not claimed: a gallery that draws a page for each part (retired)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree

from tools.system_parts import part_nodes


def _tree(root: Path, ids: list[str]) -> Path:
    root.mkdir(parents=True, exist_ok=True)
    node = {"schema": "archkeel-contract-6", "responsibilities": ["Own it."]}
    (root / ".archkeel.json").write_text(json.dumps({**node, "id": "demo"}))
    for identifier in ids:
        (root / identifier).mkdir()
        (root / identifier / "archkeel.toml").write_text("[scan]\n")
        (root / identifier / ".archkeel.json").write_text(json.dumps({**node, "id": identifier}))
    commit_tree(root)
    return root


def test_the_parts_are_the_directories_with_a_configuration_and_a_node(tmp_path: Path) -> None:
    root = _tree(tmp_path, ["two", "one"])
    assert part_nodes(root) == {"one/archkeel.toml": "one", "two/archkeel.toml": "two"}


def test_the_root_directory_is_no_part(tmp_path: Path) -> None:
    root = _tree(tmp_path, ["one"])
    (root / "archkeel.toml").write_text("[scan]\n")
    commit_tree(root)
    assert list(part_nodes(root).values()) == ["one"]


def test_a_configuration_without_a_node_is_no_part(tmp_path: Path) -> None:
    root = _tree(tmp_path, ["one", "two"])
    (root / "two" / ".archkeel.json").unlink()
    commit_tree(root)
    assert list(part_nodes(root).values()) == ["one"]


def test_a_node_without_a_text_id_is_refused(tmp_path: Path) -> None:
    root = _tree(tmp_path, ["one"])
    (root / "one" / ".archkeel.json").write_text('{"id": 3}')
    commit_tree(root)
    with pytest.raises(ValueError, match="text for `id`"):
        part_nodes(root)
