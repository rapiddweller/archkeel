# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The UML target row of a contract through the release core and the default CLI (AD-470).

Release 4.0.1 compares `declarations.uml` with the source facts. The core compares the module,
import and TypeScript symbol parts (AD-494, AD-512). Each plant is a defect that 4.0.1 reports:
a refusal, a FAIL or an UNKNOWN. The core gives no PASS for any of them.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from core_support import HONEST, case_root, run
from test_cli_core_inside_trees import tree

from archkeel.cli import core_only

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
ROW = "UML-TARGET-a2e40c5592b1b06a"
PYTHON_ROW = "UML-TARGET-c8154f2f7ddaf14c"
UNDECIDED = "the UML target: {count} assessments cannot be decided: "
NOTHING = "the UML target: the target gives no assessment that the core can make"
Plant = Callable[[dict[str, Any]], None]


@pytest.fixture(autouse=True)
def release(release_core: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)


def _copy(tmp_path: Path, name: str, plant: Plant | None = None) -> Path:
    root = tmp_path / name
    shutil.copytree(FIXTURES / name, root)
    if plant is not None:
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text(encoding="utf-8"))
        plant(contract)
        path.write_text(json.dumps(contract, indent=2), encoding="utf-8")
    # The core reads the Git head of the root, so the copy is a clean repository.
    git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]
    for command in (["init", "-q"], ["add", "-A"], ["commit", "-q", "-m", "fixture"]):
        subprocess.run([*git, *command], cwd=root, check=True, capture_output=True)
    return root


def _rows(envelope: dict[str, Any]) -> dict[str, list[str]]:
    return envelope["frame"].get("rules", {})


def _uml(contract: dict[str, Any]) -> dict[str, Any]:
    return contract["declarations"]["uml"]


def _entity(contract: dict[str, Any], identity: str) -> dict[str, Any]:
    return next(item for item in _uml(contract)["entities"] if item["id"] == identity)


# AD-494 and AD-512: the core compares the module, import and symbol assessments of a
# TypeScript target. The main arrow and its call to page are now observed. The other seven
# assessments of H-typescript remain undecided; H-uml-typescript retains three.


def _wrong_kind(contract: dict[str, Any]) -> None:
    _entity(contract, "base")["kind"] = "interface"


# Release 4.0.1 gives FAIL (exit 2) for the first three plants and UNKNOWN (exit 0) for the next
# two. It refuses the contract for the last plant: the cited file is missing. The core gives the
# same rows: FAIL (exit 1) for a symbol conflict and for an extra element of a closed scope
# (AD-512), UNKNOWN for a missing module or call.


def test_an_empty_uml_target_names_that_it_declares_nothing(tmp_path: Path) -> None:
    def empty(contract: dict[str, Any]) -> None:
        _uml(contract).update(entities=[], relationships=[], scopes=[])

    code, envelope = run("validate", "--root", str(_copy(tmp_path, "H-uml-typescript", empty)))
    assert _rows(envelope) == {
        ROW: ["uml_target", "UNKNOWN"],
        "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
        "WINDOWS-ACCEPTED": ["windows_accepted", "PASS"],
    }
    reason = "the UML target: it declares no entity, relationship or scope"
    assert envelope["frame"]["explained"][ROW] == reason
    assert (code, envelope["status"]) == (2, "UNKNOWN")


def _unknown_kind(contract: dict[str, Any]) -> None:
    _uml(contract)["entities"][0]["kind"] = "widget"


def _bad_schema_version(contract: dict[str, Any]) -> None:
    _uml(contract)["schema_version"] = "9.9.9"


def _dangling_relationship(contract: dict[str, Any]) -> None:
    edge = {"id": "bad", "kind": "calls", "source_id": "run", "target_id": "nope"}
    _uml(contract)["relationships"].append({**edge, "provenance": ["docs/target.md"]})


def _duplicate_entity(contract: dict[str, Any]) -> None:
    _uml(contract)["entities"].append(dict(_entity(contract, "port")))


def _unknown_parent(contract: dict[str, Any]) -> None:
    _entity(contract, "helper")["parent_id"] = "ghost-parent"


# Release 4.0.1 refuses each of these contracts with `contract.invalid` (exit 2).
@pytest.mark.parametrize(
    ("plant", "message"),
    [
        (_unknown_kind, "entity.kind has an invalid vocabulary value"),
        (_bad_schema_version, "uml.schema_version has an invalid vocabulary value"),
        (_dangling_relationship, "unknown relationship target"),
        (_duplicate_entity, "duplicate contract ID"),
        (_unknown_parent, "unknown lexical parent"),
    ],
    ids=lambda value: value.__name__.strip("_") if callable(value) else "",
)
def test_an_unparseable_uml_target_refuses_the_contract(
    tmp_path: Path, plant: Plant, message: str
) -> None:
    code, envelope = run("validate", "--root", str(_copy(tmp_path, "H-uml-typescript", plant)))
    assert envelope["outcome"] == "command_refused"
    assert "frame" not in envelope
    assert message in envelope["refusal"]["message"]
    # AD-735: a refusal has no verdict, so its status is null.
    assert (code, envelope["status"]) == (2, None)


def test_a_uml_target_that_changes_after_the_core_read_it_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _copy(tmp_path, "H-uml")
    exchange = core_only.exchange

    def stale(*arguments: Any, **keywords: Any) -> Any:
        answer = exchange(*arguments, **keywords)
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text(encoding="utf-8"))
        _wrong_kind(contract)
        path.write_text(json.dumps(contract, indent=2), encoding="utf-8")
        return answer

    monkeypatch.setattr(core_only, "exchange", stale)
    code, envelope = run("validate", "--root", str(root))
    assert "frame" not in envelope
    assert "contract digest differs" in envelope["refusal"]["message"]
    # AD-735: a refusal has no verdict, so its status is null.
    assert (code, envelope["status"]) == (2, None)


def test_the_python_uml_fixture_holds_only_the_sites_that_the_collector_lacks(
    tmp_path: Path,
) -> None:
    """AD-748 treats the bare annotation `_token` as a structural declaration. The Python collector
    states no `creates` and no `instance_of` site, so exactly those two assessments hold the row.
    """
    code, envelope = run("validate", "--root", str(_copy(tmp_path, "H-uml")))
    assert _rows(envelope) == {
        PYTHON_ROW: ["uml_target", "UNKNOWN"],
        "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
        "WINDOWS-ACCEPTED": ["windows_accepted", "PASS"],
    }
    reason = envelope["frame"]["explained"][PYTHON_ROW]
    assert "2 assessments cannot be decided" in reason, reason
    assert "unresolved creates site" in reason and "unresolved instance_of site" in reason, reason
    assert (code, envelope["status"]) == (2, "UNKNOWN")


def test_the_partial_plant_adds_one_cause_to_the_python_uml_row(tmp_path: Path) -> None:
    """The plant `READY = auto()` changes the row alone: it adds the absent-symbol cause.

    The unchanged project is UNKNOWN for two causes that no edit can remove (docs/known-limits.md,
    lines 219-221: the Python collector states no `creates` and no `instance_of` site). The plant
    adds a third cause, so the row names more undecided assessments after it than before it.
    """

    def causes(root: Path) -> str:
        _, envelope = run("validate", "--root", str(root))
        return str(envelope["frame"]["explained"][PYTHON_ROW])

    root = _copy(tmp_path, "H-uml")
    before = causes(root)
    assert (
        "2 assessments cannot be decided: unresolved creates site, unresolved instance_of" in before
    )
    source = root / "demo/core.py"
    text = source.read_text(encoding="utf-8")
    source.write_text(
        text.replace("from enum import Enum\n", "from enum import Enum, auto\n").replace(
            'READY = "ready"', "READY = auto()"
        ),
        encoding="utf-8",
    )
    git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]
    for command in (["add", "-A"], ["commit", "-q", "-m", "plant"]):
        subprocess.run([*git, *command], cwd=root, check=True, capture_output=True)
    after = causes(root)
    assert "4 assessments cannot be decided" in after, after
    assert "absent symbol" in after and "demo.core.State.READY" in after, after
    assert "absent symbol" not in before


def _symbol(identity: str) -> dict[str, Any]:
    return {
        "id": identity,
        "kind": "symbol",
        "qualified_name": "String",
        "language": "typescript",
        "presence": "referenced",
        "provenance": ["README.md"],
    }


def _target(path: Path, identities: list[str]) -> None:
    document = json.loads(path.read_text(encoding="utf-8"))
    entities = [_symbol(identity) for identity in identities]
    uml = {"schema_version": "1.1.0", "entities": entities, "relationships": [], "scopes": []}
    document["declarations"] = {**document.get("declarations", {}), "uml": uml}
    path.write_text(json.dumps(document), encoding="utf-8")


def test_a_mounted_contract_with_a_symbol_target_is_refused_before_collection() -> None:
    """A symbol target in any mount is refused for the TypeScript profile."""
    with case_root(HONEST) as root:
        tree(root)
        code, envelope = run("validate", "--root", str(root))
        assert (code, envelope["status"]) == (0, "PASS"), envelope
        _target(root / "inside.json", ["inner-string"])
        code, envelope = run("validate", "--root", str(root))
        assert "frame" not in envelope
        assert "symbol-level UML target" in envelope["refusal"]["message"]
        # AD-735: a refusal has no verdict, so its status is null.
        assert (code, envelope["status"]) == (2, None)
        _target(root / "architecture-contract.json", ["root-string", "root-string-2"])
        _target(root / "deep.json", ["deep-string"])
        code, envelope = run("validate", "--root", str(root))
        assert "frame" not in envelope
        assert "symbol-level UML target" in envelope["refusal"]["message"]
        # AD-735: a refusal has no verdict, so its status is null.
        assert (code, envelope["status"]) == (2, None)
