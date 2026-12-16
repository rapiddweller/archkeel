# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verification failures do not write onboarding files."""

import json
from pathlib import Path

import pytest

from archkeel.cli import core_only
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_binary import CoreBinaryNotFound
from archkeel.exchange.core_json import CoreError
from tests.plant_project import plant


def _no_core() -> Path:
    raise CoreBinaryNotFound("the core binary is missing")


def test_a_missing_core_is_reported_without_writing_files(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    root = plant(tmp_path)
    monkeypatch.setattr(core_only, "locate_core", _no_core)
    code = core_only.run(["validate", "--root", str(root), "--json"])
    document = json.loads(capsys.readouterr().out)
    assert code == 2 and document["refusal"]["kind"] == "core_binary_not_found"
    assert not (root / "archkeel.toml").exists()
    assert not (root / "architecture-contract.json").exists()


def test_a_core_failure_during_verification_does_not_change_config_or_contract(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    def exchange(*_: object, **__: object) -> tuple[bytes, int]:
        raise CoreError("the core did not answer in 1800 s")

    root = plant(tmp_path)
    files = ["archkeel.toml", "architecture-contract.json"]
    for name in files:
        (root / name).write_text("{}\n", encoding="utf-8")
    before = {name: (root / name).read_bytes() for name in files}
    monkeypatch.setattr(core_only, "locate_core", lambda: tmp_path / "archkeel-core")
    monkeypatch.setattr(scan_request, "exchange", exchange)
    code = core_only.run(["validate", "--root", str(root), "--json"])
    document = json.loads(capsys.readouterr().out)
    assert code == 2 and document["refusal"] == {
        "kind": "core_error",
        "message": "the core did not answer in 1800 s",
    }
    assert document["status"] is None and "init" not in document
    assert {name: (root / name).read_bytes() for name in files} == before
