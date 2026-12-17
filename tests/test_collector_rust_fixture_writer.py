# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The tree that `rust_repository.repository` writes: one node for each component, in its directory.

No core runs here: the writer only builds files. The layer of a component is a field of the node
(`layer_order` reads it), a published item is an operation that the consumer is granted, and a
component with a field that v6 does not have is refused, never dropped.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from rust_repository import component, repository


def _nodes(root: Path) -> dict[str, dict]:
    return {
        path.parent.name: json.loads(path.read_text())
        for path in root.glob("crates/*/.archkeel.json")
    }


def _core(tmp_path: Path) -> Path:
    core = tmp_path / "core"
    core.write_text("not a core: the writer never runs it")
    return core


def test_the_layer_of_a_component_is_a_field_of_its_node(tmp_path: Path) -> None:
    parts = (
        {**component("base", "base_crate"), "layer": "core"},
        {**component("app", "app", ("base",)), "layer": "edge"},
    )
    nodes = _nodes(repository(tmp_path / "repo", _core(tmp_path), components=parts))
    assert {name: node.get("layer") for name, node in nodes.items()} == {
        "base": "core",
        "app": "edge",
    }


def test_the_default_grant_names_the_operation_that_the_base_crate_publishes(
    tmp_path: Path,
) -> None:
    nodes = _nodes(repository(tmp_path / "repo", _core(tmp_path)))
    assert nodes["base"]["provides"] == [
        {
            "id": "api",
            "operations": [{"name": "make", "binding": "native.base_crate:make"}],
        }
    ]
    [grant] = nodes["app"]["requires"]
    assert (grant["component"], grant["through"]) == ("base", ["api.make"])


def test_a_field_that_the_contract_does_not_have_is_refused(tmp_path: Path) -> None:
    parts = ({**component("base", "base_crate"), "inside": True}, component("app", "app"))
    with pytest.raises(AssertionError, match="no field"):
        repository(tmp_path / "repo", _core(tmp_path), components=parts)
