# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1614: gaps of one kind with different causes show each cause with its count and one example.

A group that names the example of its first gap misleads the reader when the members have
different causes. The text groups by cause, shows the three largest, and counts the rest.
"""

import pytest
from test_cli_text_output import _many_gaps, _run, environment  # noqa: F401
from verification_literals import place


def _cause(cause: str, count: int, example: str, where: tuple[str, int] = ("src/m1.py", 1)) -> dict:
    """One cause row of a group, as the core publishes it (`gap_groups[].causes[]`)."""
    return {
        "cause": cause,
        "count": count,
        "example_reason": example,
        "example_locations": [place(*where)],
        "guidance": None,
    }


def _grouped(causes: list[dict]) -> dict:
    """A frame whose collection gaps form one group of the kind `source_resolution_gap`."""
    total = sum(row["count"] for row in causes)
    document = _many_gaps(total)
    document["verification"]["gap_groups"] = [
        {"kind": "source_resolution_gap", "count": total, "causes": causes}
    ]
    return document


def test_a_kind_with_several_causes_names_the_three_largest_with_one_example_each(
    capsys: pytest.CaptureFixture[str],
) -> None:
    document = _grouped(
        [
            _cause(
                "Local alias runtime conditions are not proven",
                30,
                "Local alias runtime conditions are not proven: @app/core",
            ),
            _cause("Unresolved module", 20, "Unresolved module: react"),
            _cause("dynamic_import", 5, "dynamic_import: importlib.util"),
            _cause("A form that can write any global keeps every free standard name", 3, "A form"),
            _cause("A fifth cause", 1, "A fifth cause"),
        ]
    )
    _, text = _run(document, ["validate", "--text"], capsys)
    assert "59 x a name or import that the scan cannot resolve, in 5 causes:" in text
    assert "30 x Local alias runtime conditions are not proven" in text
    assert "e.g. Local alias runtime conditions are not proven: @app/core (src/m1.py:1)" in text
    assert "20 x Unresolved module" in text and "5 x " in text
    # the fourth and fifth cause are counted, not listed
    assert "and 2 more causes (--all lists them)" in text
    assert "3 x A form that can write any global" not in text
    # the title never takes the example of the first gap for the whole group
    assert "cannot resolve: Local alias" not in text


def test_all_lists_every_cause_with_every_place(capsys: pytest.CaptureFixture[str]) -> None:
    document = _grouped(
        [
            _cause("Unresolved module", 5, "Unresolved module: a"),
            _cause("dynamic_import", 4, "dynamic_import: b"),
            _cause("other", 1, "other"),
        ]
    )
    _, text = _run(document, ["validate", "--text", "--all"], capsys)
    assert "more causes" not in text and "src/m10.py:10" in text and "1 x other" in text


def test_one_cause_keeps_the_known_form(capsys: pytest.CaptureFixture[str]) -> None:
    document = _grouped([_cause("Unresolved module", 8, "Unresolved module: a")])
    _, text = _run(document, ["validate", "--text"], capsys)
    assert "8 x a name or import that the scan cannot resolve: Unresolved module: a" in text
    assert "causes:" not in text
