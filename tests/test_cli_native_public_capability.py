# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Import-only profiles refuse symbol-level public entries at contract load."""

import json
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import edit_json
from test_collector_false_pass_sources import BASE as TS_BASE
from v6_projects import rule

from archkeel.cli import core_only


@pytest.mark.parametrize("language", ["typescript", "dart"])
@pytest.mark.parametrize("symbol", [False, True])
@pytest.mark.parametrize("interface", [False, True])
@pytest.mark.usefixtures("typescript_compiler")
def test_public_capability_at_load(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    language: str,
    symbol: bool,
    interface: bool,
) -> None:
    """A port is a module path. A symbol entry (`module:name`) is refused, whatever the rules.

    A nested node is the same case as a mounted contract was: the entry is refused where it is
    written, so the refusal of a symbol entry in a mount needs no test of its own.
    """
    if language == "typescript":
        root = tmp_path / "project"
        for name, text in TS_BASE.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        commit_tree(root)
        node_file, module, name = "src/b/.archkeel.json", "app.src.b", "hidden"
    else:
        root = dart_project(tmp_path / "project", DART_BASE)
        node_file, module, name = "lib/domain/.archkeel.json", "shop.domain.model", "Model"
    entry = f"{module}:{name}" if symbol else module
    edit_json(root, node_file, lambda node: node.update(modules=[entry]))
    if interface:
        boundary = rule("INTERFACE", "interface_boundary")
        edit_json(root, ".archkeel.json", lambda node: node["rules"].append(boundary))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, document = run("validate", "--root", str(root))
    if symbol:
        assert code == 2, document
        assert document["outcome"] == "command_refused" and "frame" not in document
        assert entry in json.dumps(document)
    else:
        assert "REQUIRES" in document["frame"]["rules"], document
        if interface:
            assert "INTERFACE" in document["frame"]["rules"], document
