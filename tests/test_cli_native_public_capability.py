# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Import-only profiles refuse symbol-level public entries at contract load."""

import json
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from test_cli_core_mounted_receipt import ONE, PARENT, inner, project
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_collector_false_pass_sources import BASE as TS_BASE

from archkeel.cli import core_only


@pytest.mark.parametrize("language", ["typescript", "dart"])
@pytest.mark.parametrize("symbol", [False, True])
@pytest.mark.parametrize("interface", [False, True])
def test_public_capability_at_load(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    language: str,
    symbol: bool,
    interface: bool,
) -> None:
    if language == "typescript":
        root = tmp_path / "project"
        for name, text in TS_BASE.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        commit_tree(root)
        component_index, module, name, provenance = 1, "app.src.b", "hidden", "README.md"
    else:
        root = dart_project(tmp_path / "project", DART_BASE)
        component_index, module, name, provenance = 0, "shop.domain.model", "Model", "p"
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    entry = f"{module}:{name}" if symbol else module
    component = contract["components"][component_index]
    component["public"] = [entry]
    if interface:
        contract["rules"].append(
            {
                "id": "INTERFACE",
                "kind": "interface_boundary",
                "rationale": "Use the public interface.",
                "provenance": [provenance],
                "decided_by": "architect",
            }
        )
    path.write_text(json.dumps(contract))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, document = run("validate", "--root", str(root))
    if symbol:
        assert code == 2, document
        text = json.dumps(document)
        assert entry in text and component["id"] in text, text
        assert ("TypeScript" if language == "typescript" else "Dart") in text, text
        if interface:
            assert "INTERFACE" in text, text
    else:
        assert "REQUIRES" in document["frame"]["rules"], document
        if interface:
            assert "INTERFACE" in document["frame"]["rules"], document


def test_a_symbol_public_entry_in_a_mounted_contract_is_refused(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = project(tmp_path, ONE, inner(), PARENT)
    path = root / "inside.json"
    contract = json.loads(path.read_text())
    entry = "app.src.a.x.one_x2e_ts:one"
    contract["components"][0]["public"] = [entry]
    contract["rules"].append(
        {
            "id": "INNER-INTERFACE",
            "kind": "interface_boundary",
            "rationale": "Use the public interface.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        }
    )
    path.write_text(json.dumps(contract))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, document = run("validate", "--root", str(root))
    text = json.dumps(document)
    assert code == 2, document
    assert entry in text and "AX" in text and "INNER-INTERFACE" in text, text
