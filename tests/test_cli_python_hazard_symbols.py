# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1670: a module with declared sites keeps its symbol records, and `boundary_types` reads them.

The facade module below has a site (`pickle`) and a typed function. Without a declaration the rule
stays UNKNOWN (`scope_incomplete`). Each site that a contract declares with an empty `changes`
lets the rule read the record and say "PASS under N declared reaches". Every counter-example keeps
the rule UNKNOWN: an undeclared site, a declared change of the module, a site that can write the
names of the product, and a definition with two shapes.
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

# Sites of `PICKLE`: the name on line 1 and the call on line 3.
PICKLE = (
    "import pickle\ndef place() -> int:\n    return len(pickle.dumps(1))\n__all__ = ['place']\n"
)


def declare(name: str, line: int, **fields: Any) -> dict[str, Any]:
    return {
        "id": f"D-{name}-{line}",
        "module": "app.api",
        "name": name,
        "line": line,
        "loads": [],
        "changes": [],
        "rationale": "A plant: the site reads and loads nothing.",
        "provenance": ["docs/p.md"],
    } | fields


BOTH = [declare("pickle", 1), declare("pickle.dumps", 3)]


def decide(
    binary: Path, tmp_path: Path, api: str, declared: list[dict[str, Any]]
) -> dict[str, Any]:
    root = project(
        Path(tempfile.mkdtemp(dir=tmp_path)) / "p", Plant(api, "PASS", {}, public=("app.api",))
    )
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
    result = decide(release_core, tmp_path, PICKLE, BOTH)
    assert row(result) == ("PASS", None), result
    assert causes(result) == []
    assert result["frame"]["premises"][RULE], "the PASS names its declared reaches"


def test_an_undeclared_site_keeps_the_rule_unknown(release_core: Path, tmp_path: Path) -> None:
    result = decide(release_core, tmp_path, PICKLE, BOTH[:1])
    assert row(result) == ("UNKNOWN", "scope_incomplete"), result


def test_a_declared_change_of_the_module_keeps_the_rule_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    declared = [BOTH[0], declare("pickle.dumps", 3, changes=["app"])]
    assert row(decide(release_core, tmp_path, PICKLE, declared)) == ("UNKNOWN", "scope_incomplete")


@pytest.mark.parametrize("namespace", ["globals()", "vars()", "mapping"])
def test_an_eval_that_can_write_the_names_of_the_module_gets_no_record(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    api = f"def place(mapping) -> int:\n    return eval('1', {namespace})\n__all__ = ['place']\n"
    declared = [declare(name, 2) for name in ("eval", "globals", "vars") if name in namespace]
    declared = declared or [declare("eval", 2)]
    result = decide(release_core, tmp_path, api, declared)
    assert row(result)[0] == "UNKNOWN", result
    assert any("no_record" in text for text in causes(result)), causes(result)


def test_an_eval_with_a_new_mapping_keeps_its_record(release_core: Path, tmp_path: Path) -> None:
    api = "def place() -> int:\n    return eval('1', {})\n__all__ = ['place']\n"
    result = decide(release_core, tmp_path, api, [declare("eval", 2)])
    assert row(result) == ("PASS", None), result


def test_a_definition_with_two_shapes_gets_no_record_even_when_its_sites_are_declared(
    release_core: Path, tmp_path: Path
) -> None:
    api = (
        "import pickle\nif pickle:\n    def place() -> int:\n        return 1\n"
        "else:\n    def place() -> str:\n        return ''\n__all__ = ['place']\n"
    )
    result = decide(release_core, tmp_path, api, [declare("pickle", 1, count=1)])
    assert row(result)[0] == "UNKNOWN", result
    assert any("no_record" in text for text in causes(result)), causes(result)
