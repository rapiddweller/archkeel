# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Marker-6 policies through the installed entry point, including their proof and origin."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import rows, verdict
from v6_projects import project, rule

PAGE = "src/app/page.py"
LITERALS = "PYTHON-DEFAULT/app/string_literal_compare"
PARSE = "app.page.parse"
EXCEPTION = rule(
    "WIRE",
    "forbidden_construct",
    source="app",
    constructs=["string_literal_compare"],
    exact_sources=[PARSE],
)


def test_defaults_cover_only_the_python_inventory(release_core: Path, tmp_path: Path) -> None:
    source = """def read(x):
    getattr(x, 'field')
    hasattr(x, 'field')
    setattr(x, 'field', 1)
    delattr(x, 'field')
    return x == 'ready'
"""
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}))
    frame = result["frame"]
    assert result["exit_code"] == 1
    assert frame["verification"]["declared_rules_count"] == 0
    assert frame["verification"]["builtin_checks_count"] == 7
    for line, kind in enumerate(
        ("getattr", "hasattr", "setattr", "delattr", "string_literal_compare"), start=2
    ):
        identifier = f"PYTHON-DEFAULT/app/{kind}"
        assert rows(result)[identifier] == "FAIL"
        (detail,) = frame["details"][identifier]
        assert detail["source"] == f"app.page.read ({kind})"
        location = frame["locations"][detail["evidence"][0]]
        assert (location["path"], location["line"]) == (PAGE, line)


def test_used_exception_is_visible(release_core: Path, tmp_path: Path) -> None:
    source = "def parse(x):\n    return x == 'ready'\n"
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    frame = result["frame"]
    assert rows(result)["WIRE"] == result["status"] == "CONDITIONAL_PASS"
    assert PARSE in result["label"]
    assert frame["premises"] == {"WIRE": [{"kind": "exact_source", "subject": PARSE}]}
    assert LITERALS not in rows(result)
    assert frame["verification"]["declared_rules_count"] == 1
    assert frame["verification"]["builtin_checks_count"] == 6


@pytest.mark.parametrize(
    "source",
    [
        "def parse(x=x == 'bad'): pass",
        "def parse(x: value == 'bad'): pass",
        "def parse() -> (value == 'bad'): pass",
        "@decorate(x == 'bad')\ndef parse(): pass",
        "def parse(): return lambda x: x == 'bad'",
        "def parse():\n    def nested(x): return x == 'bad'",
        "def parse(x): return x == 'ok'\ndef other(x): return x == 'bad'",
    ],
)
def test_exception_stops_at_the_named_function(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    assert rows(result)["WIRE"] == "FAIL"
    (detail,) = result["frame"]["details"]["WIRE"]
    assert detail["source"] != f"{PARSE} (string_literal_compare)"
    assert "WIRE" not in result["frame"].get("premises", {})


@pytest.mark.parametrize(
    "change",
    [
        {"allowed_sources": ["app"], "exact_sources": []},
        {"decided_by": "agent"},
        {"constructs": ["string_literal_compare", "getattr"]},
        {"exact_sources": ["app.page"]},
    ],
)
def test_broad_or_unauthorized_permissions_cannot_turn_off_the_default(
    release_core: Path, tmp_path: Path, change: dict[str, object]
) -> None:
    source = "def parse(x): return x == 'ready'\n"
    tree = project(tmp_path, "python", {PAGE: source}, rules=[{**EXCEPTION, **change}])
    result = verdict(release_core, tree)
    assert rows(result)[LITERALS] == "FAIL"
    assert "WIRE" not in result["frame"].get("premises", {})


def test_exception_never_approves_another_construct_or_a_window(
    release_core: Path, tmp_path: Path
) -> None:
    source = "def parse(x): return getattr(x, x.name) == 'ready'\n"
    result = verdict(release_core, project(tmp_path, "python", {PAGE: source}, rules=[EXCEPTION]))
    assert rows(result)["WIRE"] == "CONDITIONAL_PASS"
    assert rows(result)["PYTHON-DEFAULT/app/getattr"] == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["exit_code"] == 1
