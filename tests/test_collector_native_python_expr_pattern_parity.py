# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Counter-example probes for Python expressioncheck and patterncheck through archkeel-core."""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, RULE, project, rows, rules, verdict

EXPRESSIONCHECK_CASES: dict[str, str] = {
    "duplicate-param-def": "def f(a, a): pass\n",
    "duplicate-param-lambda": "f = lambda a, a: 1\n",
    "debug-param-def": "def f(__debug__): pass\n",
    "debug-assign": "__debug__ = 1\n",
    "single-starred-assign": "*a = 1\n",
    "multiple-starred-assign": "(a, *b, *c) = x\n",
    "unpack-256-before-star": "(" + "x," * 256 + "*rest) = values\n",
    "for-multiple-starred": "for a, *b, *c in x: pass\n",
    "genexpr-assign-target": "(x for x in y) = 1\n",
    "comp-starred-target-alone": "[1 for *x in y]\n",
    "comp-yield-if": "def f():\n    return [x for x in y if (yield 1)]\n",
    "comp-walrus-iter": "[x for x in (y := [1])]\n",
    "comp-walrus-class": "class C:\n    xs = [y := 1 for x in z]\n",
    "comp-walrus-rebind": "[x for x in values if (y := 1) for y in values]\n",
    "unparenthesized-bool-star": "x = [*a or b]\n",
}

PATTERNCHECK_CASES: dict[str, str] = {
    "match-dup-capture-seq": "match v:\n    case [x, x]: pass\n",
    "match-dup-capture-as": "match v:\n    case x as x: pass\n",
    "match-dup-capture-map": "match v:\n    case {1: x, 2: x}: pass\n",
    "match-dup-capture-rest": "match v:\n    case {1: x, **x}: pass\n",
    "match-irrefutable-name": "match v:\n    case x: pass\n    case 1: pass\n",
    "match-irrefutable-wild": "match v:\n    case _: pass\n    case 1: pass\n",
    "match-irrefutable-or": "match v:\n    case x | 1: pass\n",
    "match-or-diff-bindings": "match v:\n    case [x] | [y]: pass\n",
    "match-dup-map-key-str": "match v:\n    case {'a': 1, 'a': 2}: pass\n",
    "match-dup-map-key-bool-int": "match v:\n    case {0: 1, False: 2}: pass\n",
    "match-dup-class-kw": "match v:\n    case C(x=1, x=2): pass\n",
    "match-multiple-star": "match v:\n    case [*a, *b]: pass\n",
    "match-256-before-star": "match v:\n    case [" + "_," * 256 + "*r]: pass\n",
    "match-fstring-value": "match v:\n    case f'{a}': pass\n",
    "match-rest-not-last": "match v:\n    case {**rest, 'a': 1}: pass\n",
    "match-debug-capture": "match v:\n    case __debug__: pass\n",
}

VALID_CASES: dict[str, str] = {
    "parenthesized-bool-star": "x = [*(a or b)]\n",
    "valid-match-capture-nonlocal": (
        "def f():\n    match v:\n        case x: pass\n    def g():\n        nonlocal x\n"
    ),
}

ALL_INVALID = {**EXPRESSIONCHECK_CASES, **PATTERNCHECK_CASES}


def _clean_rules() -> list[dict[str, object]]:
    reverse = {**rules()[0], "source": "app.service", "target": "app.client"}
    return [reverse, *rules()[1:], {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]


@pytest.mark.parametrize("name", ALL_INVALID)
def test_invalid_expr_or_pattern_keeps_exception_gap_and_unknown_verdict(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files = {**BASE, "src/app/client.py": ALL_INVALID[name]}
    result = verdict(release_core, project(tmp_path, files, contract_rules=_clean_rules()))
    assert (result["status"], result["exit_code"]) == ("UNKNOWN", 3), (name, result)
    assert rows(result)["FORBID"] == "UNKNOWN", (name, rows(result))
    gaps = result["frame"]["collection_gaps"]
    assert any(
        gap["kind"] == "exception_gap"
        and any("src/app/client" in subject for subject in gap["subjects"])
        for gap in gaps
    ), (name, gaps)


@pytest.mark.parametrize("name", VALID_CASES)
def test_valid_expr_and_pattern_forms_pass_through_core_scan(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files = {**BASE, "src/app/client.py": VALID_CASES[name]}
    result = verdict(release_core, project(tmp_path, files, contract_rules=_clean_rules()))
    assert (result["status"], result["exit_code"]) == ("PASS", 0), (name, result)
    assert rows(result)["FORBID"] == "PASS", (name, rows(result))
    assert result["frame"]["collection_gaps"] == [], (name, result["frame"]["collection_gaps"])
