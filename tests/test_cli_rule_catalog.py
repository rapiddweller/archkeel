# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release core owns the rule forms that the CLI, schemas and docs expose."""

import json
import subprocess
from pathlib import Path

import pytest
from core_support import release_core  # noqa: F401

from archkeel.cli.core_only import run
from tools.rule_catalog import ROOT, Catalog, artifacts


def test_rules_json_matches_the_core_and_generated_files(
    release_core: Path,  # noqa: F811
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.chdir(tmp_path)
    assert run(["rules", "--json"]) == 0
    served: Catalog = json.loads(capsys.readouterr().out)
    native = subprocess.check_output([release_core, "rules"], text=True)
    assert served == json.loads(native)
    assert all(path.read_text(encoding="utf-8") == expected for path, expected in artifacts(served))

    rules = {row["kind"]: row for row in served["rules"]}
    assert len(rules) == len(served["rules"])
    assert rules["protocol_declarations"]["status"]["python"] == "decided"
    assert rules["protocol_declarations"]["status"]["rust"] == "refused"
    assert rules["catalog_use"]["status"]["python"] == "not_ported"
    assert not rules["allowed_dependency"]["decides_doors"]
    assert rules["allowed_dependency"]["window_kinds"] == []
    assert rules["file_size"]["status"] == dict.fromkeys(served["languages"], "decided")
    assert rules["file_size"]["decides_doors"]
    assert rules["file_size"]["window_kinds"] == []
    assert "pair_dispatch" in rules["complete_requires"]["window_kinds"]
    assert [row["id"] for row in served["built_in"]] == ["FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"]
    assert served["window_diagnoses"] == [
        "missing_call_evidence",
        "runtime_selection",
        "build_effect",
        "unchecked_first_hop",
    ]

    schema = json.loads(
        (ROOT / "schema/architecture-contract-3.24.schema.json").read_text(encoding="utf-8")
    )
    declarations = {row["id"]: row for row in served["declarations"]}
    for identifier, name in (
        ("trojan_horse_reach", "trojanHorseReach"),
        ("premises", "premise"),
        ("compat", "compatibilityShim"),
    ):
        row = declarations[identifier]
        definition = schema["$defs"][name]
        assert set(row["required"]) == set(definition["required"])
        assert set(row["optional"]) == definition["properties"].keys() - set(row["required"])


def test_rules_prints_short_text_without_a_project(
    release_core: Path,  # noqa: F811
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    assert release_core.is_file()
    monkeypatch.chdir(tmp_path)
    assert run(["rules"]) == 0
    output = capsys.readouterr().out
    assert "allowed_dependency (permission)" in output
    assert "catalog_use (not ported)" in output
    assert "WINDOWS-ACCEPTED:" in output
    assert "Window diagnoses:" in output and "build_effect" in output
