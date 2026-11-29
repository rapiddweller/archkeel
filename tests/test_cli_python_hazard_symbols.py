# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1690: a module whose sites only read keeps its symbol records for `boundary_types`.

The facade module below reads the data files of a package (`importlib.resources.files`, two sites).
Without a declaration the rule stays UNKNOWN (`scope_incomplete`). Each site that a contract
declares with an empty `changes` lets the rule read the record and say "PASS under N declared
reaches". Every counter-example keeps the rule UNKNOWN: an undeclared site, a declared change of
the module, a site that can write the names of the module, a definition with two shapes, and a
decorator that replaces the function.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any

import pytest
from boundary_types_plants import Plant
from boundary_types_sources import RULE, project
from test_cli_core_only_scan import command

FILES = "from importlib.resources import files\n"
READS = FILES + "def place() -> str:\n    return files('app').name\n__all__ = ['place']\n"


def declare(name: str, line: int, **fields: Any) -> dict[str, Any]:
    return {
        "id": f"D-{name}-{line}",
        "module": "app.api",
        "name": name,
        "line": line,
        "loads": ["app"],
        "changes": [],
        "rationale": "A plant: the site reads the data files of the package and writes no name.",
        "provenance": ["docs/p.md"],
    } | fields


# The two sites of `READS`: the import on line 1 and the call on line 3.
BOTH = [declare("importlib.resources.files", 1), declare("importlib.resources.files", 3)]


def decide(
    binary: Path, tmp_path: Path, api: str, declared: list[dict[str, Any]]
) -> dict[str, Any]:
    root = Path(tempfile.mkdtemp(dir=tmp_path)) / "p"
    project(root, Plant(api, "PASS", {}, public=("app.api",)))
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.20.0"
    contract["declarations"] = {"trojan_horse_reach": declared}
    path.write_text(json.dumps(contract))
    return json.loads(command(binary, root, "--json").stdout)


def row(result: dict[str, Any]) -> tuple[str, str | None]:
    frame = result["frame"]
    return frame["rules"][RULE][1], frame["unknown_kinds"].get(RULE)


def causes(result: dict[str, Any]) -> list[str]:
    return [gap["reason"] for gap in result["gaps"] if gap["kind"] == "boundary_type_position"]


def test_every_site_declared_gives_each_name_a_record_and_a_pass_under_the_reach(
    release_core: Path, tmp_path: Path
) -> None:
    result = decide(release_core, tmp_path, READS, BOTH)
    assert row(result) == ("PASS", None), result
    assert causes(result) == []
    assert result["frame"]["premises"][RULE], "the PASS names its declared reaches"


def test_an_undeclared_site_keeps_the_rule_unknown(release_core: Path, tmp_path: Path) -> None:
    result = decide(release_core, tmp_path, READS, BOTH[:1])
    assert row(result) == ("UNKNOWN", "scope_incomplete"), result


def test_a_declared_change_of_the_module_keeps_the_rule_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [BOTH[0], declare("importlib.resources.files", 3, changes=["app"])]
    assert row(decide(release_core, tmp_path, READS, declared)) == ("UNKNOWN", "scope_incomplete")


@pytest.mark.parametrize("namespace", ["{}", "globals()", "vars()", "mapping"])
def test_an_eval_gets_no_record_even_when_its_site_is_declared(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    api = f"def place(mapping) -> int:\n    return eval('1', {namespace})\n__all__ = ['place']\n"
    declared = [declare(name, 2) for name in ("eval", "globals", "vars") if name in api]
    result = decide(release_core, tmp_path, api, declared)
    assert row(result)[0] == "UNKNOWN", result
    assert any("no_record" in text for text in causes(result)), causes(result)


def test_a_write_through_globals_gets_no_record_and_never_a_false_verdict(
    release_core: Path, tmp_path: Path
) -> None:
    """Python 3.12: `place` is the lambda, so `int` is false. The core must not say PASS."""
    api = (
        "def place() -> int:\n    return 1\n\n\n"
        "globals()['place'] = lambda: 'text'\n__all__ = ['place']\n"
    )
    result = decide(release_core, tmp_path, api, [declare("globals", 5)])
    assert row(result)[0] != "PASS", result
    assert any("no_record" in text for text in causes(result)), causes(result)


def test_a_definition_with_two_shapes_gets_no_record_even_when_its_sites_are_declared(
    release_core: Path, tmp_path: Path
) -> None:
    api = (
        FILES + "if files:\n    def place() -> int:\n        return 1\n"
        "else:\n    def place() -> str:\n        return ''\n__all__ = ['place']\n"
    )
    declared = [declare("importlib.resources.files", 1), declare("importlib.resources.files", 2)]
    result = decide(release_core, tmp_path, api, declared)
    assert row(result)[0] == "UNKNOWN", result
    assert any("no_record" in text for text in causes(result)), causes(result)


def test_a_decorator_that_replaces_the_function_gets_no_record_in_a_declared_module(
    release_core: Path, tmp_path: Path
) -> None:
    """The decorator returns `str`: the name `place` is no function. Python 3.12 says so."""
    api = FILES + (
        "def replace(function):\n    return str\n"
        "@replace\ndef place() -> int:\n    return 1\n__all__ = ['place']\n"
    )
    result = decide(release_core, tmp_path, api, [declare("importlib.resources.files", 1)])
    assert row(result)[0] == "UNKNOWN", result
    assert any("no_record" in text or "wrapped" in text for text in causes(result)), causes(result)
