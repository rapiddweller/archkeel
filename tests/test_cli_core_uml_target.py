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
from core_support import run

from archkeel.cli import core_only
from archkeel.exchange import scan as scan_request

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


def _wrong_kind(contract: dict[str, Any]) -> None:
    _entity(contract, "base")["kind"] = "interface"


def test_a_uml_target_that_changes_after_the_core_read_it_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = _copy(tmp_path, "H-uml")
    exchange = scan_request.exchange

    def stale(*arguments: Any, **keywords: Any) -> Any:
        answer = exchange(*arguments, **keywords)
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text(encoding="utf-8"))
        _wrong_kind(contract)
        path.write_text(json.dumps(contract, indent=2), encoding="utf-8")
        return answer

    monkeypatch.setattr(scan_request, "exchange", stale)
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
    rows = _rows(envelope)
    assert rows[PYTHON_ROW] == ["uml_target", "UNKNOWN"]
    assert rows["FIXED-RUNTIME-LOAD"] == ["fixed_runtime_load", "PASS"]
    assert rows["WINDOWS-ACCEPTED"] == ["windows_accepted", "PASS"]
    assert {rule for rule, (_, verdict) in rows.items() if verdict != "PASS"} == {PYTHON_ROW}
    reason = envelope["frame"]["explained"][PYTHON_ROW]
    assert "2 assessments cannot be decided" in reason, reason
    assert "unresolved creates site" in reason and "unresolved instance_of site" in reason, reason
    assert (code, envelope["status"]) == (3, "UNKNOWN")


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
