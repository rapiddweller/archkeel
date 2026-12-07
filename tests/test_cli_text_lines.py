# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The text of a run: its violation lines, its call summary and the gap list of validate and report.

These tests were part of the baseline test files; the guarantees do not depend on a baseline.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pytest
from python_interface_plants import DEFINES, IMPL, LIB, Plant, build
from test_cli_core_only_boundary import frame
from test_cli_native_python_imports import verdict
from test_cli_text_output import _run, environment  # noqa: F401

from archkeel.cli.core_frame import Status

ENTRY = ("app.lib.impl:f",)
FILES = {LIB: "", IMPL: DEFINES, "src/app/sink.py": "def sink(value: object) -> None:\n    pass\n"}
HEAD = "from app.lib.impl import f\nimport importlib\n"
LOAD = "def load(name):\n    return importlib.import_module(name)\n"
UNREAD = "import app.lib as pkg\nfrom app.sink import sink\nsink(pkg)\n"


def _violations(count: int) -> dict:
    document = json.loads(frame(Status.FAIL))
    row = document["details"]["R1"][0]
    document["details"]["R1"] = [dict(row, source=f"app.m{n}") for n in range(count)]
    document["violations"] = {"R1": count}
    return document


def test_each_violation_is_listed_and_asked_to_be_removed(
    capsys: pytest.CaptureFixture[str],
) -> None:
    _, text = _run(_violations(2), ["validate", "--text"], capsys)
    assert "remove the 2 violations" in text and "Violations (2):" in text


def test_a_repeated_line_is_one_line_with_a_count(capsys: pytest.CaptureFixture[str]) -> None:
    document = _violations(2)
    document["details"]["R1"][1] = dict(document["details"]["R1"][0])
    _, text = _run(document, ["validate", "--text"], capsys)
    assert text.count("R1: forbidden dependency: app.m0 -> app.b") == 1 and "(x2)" in text


def test_the_call_summary_shows_the_percentage_and_the_meaning() -> None:
    from archkeel.cli.core_evidence import call_lines

    counts = {
        "calls_total": 6399,
        "calls_resolved": 370,
        "calls_partial": 0,
        "calls_builtin": 100,
        "calls_external": 200,
        "calls_unresolved": 5729,
    }
    first, meaning = call_lines(counts)
    assert first.startswith("Calls: 370 of 6399 resolved (5.8%)")
    assert "stays UNKNOWN" in meaning
    assert call_lines(None) == [] and call_lines({**counts, "calls_total": 0})[0].count("n/a")


def test_validate_and_report_give_the_same_gap_list(release_core: Path, tmp_path: Path) -> None:
    root = tmp_path / "a"
    root.mkdir()
    root = build(
        root, Plant("causes", HEAD + UNREAD + "f()\n" + LOAD, ENTRY, FILES, core=("UNKNOWN",))
    )
    checked = verdict(release_core, root, "validate")
    reported = verdict(release_core, root, "report")

    def listed(result: dict[str, Any]) -> tuple[list[str], list[str]]:
        found = result["frame"]
        collection = [json.dumps(g, sort_keys=True) for g in found["collection_gaps"]]
        return collection, [json.dumps(g, sort_keys=True) for g in result["gaps"]]

    assert listed(checked) == listed(reported)
    assert listed(checked)[0], "the plant has a collector gap"
    shutil.rmtree(root)
