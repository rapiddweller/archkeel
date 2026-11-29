# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2239, AD-1680: a user-code site under the premise `user_code_outside_product`.

Runs through the release core. Consumer: a CI job of a data generator that evaluates user text
by design. The contract states the site and the premise. A fresh or unknown namespace stands and
the PASS names the premise `user_code_outside_product`. A shared or default namespace, and a
module that changes the import system, refuse the record (not applied).
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from test_cli_core_only_scan import command
from test_cli_native_python_imports import project, rows, verdict
from test_cli_python_gap_effects import FILES, ON_FILES, RULES
from test_cli_python_trojan_horse_reach import GIT

PREMISE = {
    "id": "P-USER",
    "name": "user_code_outside_product",
    "rationale": "The expression text is user input.",
    "provenance": ["p"],
}
RECORD = {
    "id": "U-EVAL",
    "module": "app.service.model",
    "trojan_horse": "eval",
    "line": 2,
    "changes": [],
    "user_code": True,
    "rationale": "The text is user input.",
    "provenance": ["p"],
}


def scanned(binary: Path, root: Path, source: str, *, line: int = 2) -> dict[str, Any]:
    project(root, {**FILES, "src/app/service/model.py": source}, contract_rules=RULES)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.23.0"
    contract["declarations"] = {
        "trojan_horse_reach": [{**RECORD, "line": line}],
        "premises": [PREMISE],
    }
    path.write_text(json.dumps(contract))
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "user"], check=True, env=GIT)
    return verdict(binary, root)


def site(namespace: str) -> str:
    return f"def run(text, scope):\n    return eval(text{namespace})\n"


def decided(result: dict[str, Any]) -> bool:
    return set(rows(result).values()) == {"PASS"}


@pytest.mark.parametrize("namespace", [", {}", ", scope"])
def test_a_fresh_or_unknown_namespace_passes_under_the_user_code_premise(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    assert decided(result), result
    assuming = result["frame"]["assuming"]
    assert assuming == "premise user_code_outside_product (user-code site U-EVAL)", assuming
    assert not any(gap["kind"] == "trojan_horse_reach.invalid" for gap in result["gaps"])
    text = command(release_core, tmp_path, "--text").stdout
    assert "premise user_code_outside_product (user-code site U-EVAL)" in text, text
    assert "declared reach" not in text, text


@pytest.mark.parametrize("namespace", ["", ", globals()", ", vars()", ", locals()"])
def test_a_shared_or_default_namespace_refuses_the_record(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "UNKNOWN" for rule in RULES}
    assert rows(result) == expected, result
    (gap,) = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.invalid"]
    assert "not applied" in gap["reason"] and "user_code_outside_product" in gap["reason"], gap


def test_a_module_that_changes_the_import_system_refuses_the_record(
    release_core: Path, tmp_path: Path
) -> None:
    source = "import sys\nsys.modules['x'] = sys\n" + site(", {}")
    result = scanned(release_core, tmp_path, source, line=4)
    gaps = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.invalid"]
    assert gaps and "import system" in gaps[0]["reason"], result["gaps"]
    assert not decided(result)
