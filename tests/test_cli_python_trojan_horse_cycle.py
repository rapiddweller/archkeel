# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1057: a cycle that rests on a declared reach names the declaration and the module edge.

Consumer: a person who reads a FAIL of a cycle rule and must find which declaration of the
contract closes the cycle. The step of the cycle that has no observed import lists the declared
edge: the declaration id, the module of its site and the module that it may load. Python runs the
truth: the declared load is a real import of the evaluated text.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_native_python_imports import command, rows
from test_cli_python_trojan_horse_reach import TROJAN_HORSE, declaration, scanned, truth

MODEL = "src/app/service/model.py"


def test_a_cycle_through_a_declared_load_names_the_declaration_and_the_edge(
    release_core: Path, tmp_path: Path
) -> None:
    result = scanned(
        release_core, tmp_path, {MODEL: TROJAN_HORSE}, [declaration(loads=["app.client.page"])]
    )
    assert rows(result)["CYCLES"] == "FAIL", result
    load = "import app.service.model, sys; print('app.client.page' in sys.modules)"
    assert truth(tmp_path, "__import__('app.client.page')", load) == "True"

    cycles = result["frame"]["explain"]["cycles"]["CYCLES"]["items"]
    declared = [edge for step in cycles[0]["path"] for edge in step.get("declared", [])]
    assert declared == [
        {
            "declaration": "D-EVAL",
            "source": "app.service.model",
            "target": "app.client.page",
        }
    ], cycles
    observed = [step for step in cycles[0]["path"] if not step.get("possible")]
    assert observed and all("declared" not in step for step in observed), cycles

    text = command(release_core, tmp_path, "--text").stdout
    assert "app.service.model -> app.client.page, declared by D-EVAL" in text, text


@pytest.mark.parametrize(
    ("extra_source", "declared_loads", "suppliers"),
    [
        ("import app.client.page\n", [("D-EVAL", 2, "app.client.page")], []),
        (
            'OTHER = eval(os.environ.get("OTHER", "1"))\n',
            [("D-EVAL", 2, "app.client.page"), ("D-SECOND", 3, "app.client.page")],
            ["D-EVAL", "D-SECOND"],
        ),
        ("", [("D-EVAL", 2, "app.missing")], []),
    ],
    ids=["observed-alternative", "declared-alternatives", "missing-supplier"],
)
def test_cycle_steps_name_suppliers_only_without_observed_support(
    release_core: Path,
    tmp_path: Path,
    extra_source: str,
    declared_loads: list[tuple[str, int, str]],
    suppliers: list[str],
) -> None:
    declarations = [
        declaration(id=site, line=line, loads=[target]) for site, line, target in declared_loads
    ]
    result = scanned(release_core, tmp_path, {MODEL: TROJAN_HORSE + extra_source}, declarations)
    frame = result["frame"]
    assert frame["rule_windows"]["CYCLES"]["count"] == len(declarations)
    assert frame.get("fail_from_declared_reach", {}).get("CYCLES", []) == suppliers
    if not extra_source:
        # Per rule (AD-2260 rule 9): the declared load of a module that the scan does not hold
        # adds no edge, so the cycle rule reads PASS over its written doors; the eval of the
        # model stays an unapproved window (FAIL of `WINDOWS-ACCEPTED`), attached to the rule.
        assert rows(result)["CYCLES"] == "PASS"
        assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
        assert "CYCLES" not in frame.get("details", {})
        return
    assert rows(result)["CYCLES"] == "FAIL"
    [cycle] = frame["explain"]["cycles"]["CYCLES"]["items"]
    [finding] = frame["details"]["CYCLES"]
    assert cycle["id"] == finding["id"]
    [step] = [step for step in cycle["path"] if step["from"] == "service"]
    assert step.get("possible", False) == bool(suppliers)
    assert [edge["declaration"] for edge in step.get("declared", [])] == suppliers
    assert step["imports"] == len(declarations) + int(not suppliers)
    assert step["evidence"]
