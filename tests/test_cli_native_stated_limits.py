# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-500: a stated unsupported feature holds only the rules that read it.

A collector that states that it reads no dependency symbol and no module interface (the linked
TypeScript collector without `script-globals-v1`) gets each reader of one feature UNKNOWN, and each
rule that reads only module-level import edges is decided, also when its edge is a violation.
The Python survey states both features as supported since AD-504, so its readers are decided.
"""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, RULE, edit_json, project, rows, rules, verdict

EDGE_RULES = ("FORBID", "ASSIGN", "CYCLES", "EXTERNAL", "FIXED-RUNTIME-LOAD")
# AD-1048: the symbol of a `target_symbol` rule must exist, so `service` declares `OTHER`.
SERVICE = {"src/app/service.py": "VALUE = 1\nOTHER = 2\n"}
WITH_OTHER = {**BASE, **SERVICE}
VIOLATION = {**WITH_OTHER, "src/app/client.py": "from app.service import VALUE\n"}


def symbol_rule(contract: dict[str, Any]) -> str:
    contract["rules"].append(
        {
            **RULE,
            "id": "SYMBOL",
            "kind": "forbidden_dependency",
            "source": "app.client",
            "target": "app.service",
            "target_symbol": "OTHER",
            "include_type_checking": True,
        }
    )
    return "SYMBOL"


def interface_rule(contract: dict[str, Any]) -> str:
    # AD-1048: with no published port the rule examines nothing; the helper's service node
    # publishes the module `app.service`.
    contract["rules"].append({**RULE, "id": "BOUNDARY", "kind": "interface_boundary"})
    return "BOUNDARY"


# Not claimed (a v6 port is a module path or an operation): a symbol `through` port
# (`app.service:VALUE`) and a symbol `public` entry. Both are refused where they are written
# (`test_cli_native_public_capability.py`), so no reader of them holds a rule.
PLANTS: dict[str, Callable[[dict[str, Any]], str]] = {
    "dependency_symbols-target_symbol": symbol_rule,
    "interface_boundary-rule": interface_rule,
}


def planted(root: Path, files: dict[str, str], plant: Callable[[dict[str, Any]], str]) -> str:
    project(root, files, contract_rules=rules())
    reader: list[str] = []
    edit_json(root, ".archkeel.json", lambda contract: reader.append(plant(contract)))
    return reader[0]


@pytest.mark.parametrize("name", PLANTS)
def test_the_python_survey_decides_each_reader_of_a_symbol_or_an_interface(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    reader = planted(tmp_path, WITH_OTHER, PLANTS[name])
    result = verdict(release_core, tmp_path, "report")
    found = rows(result)
    assert found[reader] == "PASS", result["frame"]["explained"]
    assert {rule: found[rule] for rule in EDGE_RULES} == dict.fromkeys(EDGE_RULES, "PASS")
    assert "profile" not in json.dumps(result["frame"]["explained"])


@pytest.mark.parametrize("name", PLANTS)
def test_a_decided_reader_hides_no_edge_violation(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    reader = planted(tmp_path, VIOLATION, PLANTS[name])
    result = verdict(release_core, tmp_path, "report")
    found = rows(result)
    assert found["FORBID"] == "FAIL"
    assert found[reader] in {"PASS", "FAIL"}, result["frame"]["explained"]
