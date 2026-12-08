# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`fixtures/F-architecture` as one system: the shop part and the tests part, decided once.

The root contract holds every rule. Each plant changes one file and one rule changes its row, so
the tests read the rows of the rules, not the status of the run.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT
from shop_system import shop_verdict

from tools.fixture_tree import fixture_tree

SHOP = ROOT / "fixtures/F-architecture"
CONSTRUCTS = {
    "CONSTRUCT-NO-ANY",
    "CONSTRUCT-NO-ASSERT",
    "CONSTRUCT-NO-BROAD-EXCEPT",
    "CONSTRUCT-NO-DYNAMIC",
    "CONSTRUCT-NO-PLACEHOLDER",
    "CONSTRUCT-NO-STRING-LITERAL-COMPARE",
}
# The one `import` that `complete_requires` cannot decide: a name imported only for type checking
# (`shop/app/orders.py`) has no proven use, so no port matches (`requires.rs`, `permission` None).
TYPE_ONLY = "    from shop.store.sqlite import Connection\n"


def _rows(frame: dict[str, Any]) -> dict[str, str]:
    return {rule: row[1] for rule, row in frame["rules"].items()}


def _held(rows: dict[str, str]) -> dict[str, str]:
    """The rows that are not PASS."""
    return {rule: status for rule, status in rows.items() if status != "PASS"}


def _plant(release_core: Path, *edits: dict[str, str]) -> dict[str, Any]:
    with fixture_tree(SHOP, list(edits) or None) as root:
        return shop_verdict(release_core, root)


def test_the_clean_system_holds_only_what_the_instrument_cannot_decide(release_core: Path) -> None:
    result = _plant(release_core)
    held = _held(_rows(result["frame"]))
    # Per rule. The six construct rows have no receipt in a system run (a finding for the join);
    # `REQUIRES-COMPLETE` holds one import that only type checking reads (control below).
    assert held == {**dict.fromkeys(CONSTRUCTS, "UNKNOWN"), "REQUIRES-COMPLETE": "UNKNOWN"}
    assert result["frame"]["unknown_kinds"]["REQUIRES-COMPLETE"] == "undecided"
    assert {result["frame"]["unknown_kinds"][rule] for rule in CONSTRUCTS} == {"no_receipt"}
    assert (result["status"], result["exit_code"]) == ("UNKNOWN", 2)


def test_without_the_type_only_import_the_requires_row_is_decided(release_core: Path) -> None:
    """Control: the held import is the cause of the hold, not the whole rule."""
    edit = {"path": "shop/app/orders.py", "old": TYPE_ONLY, "new": "    pass\n"}
    rows = _rows(_plant(release_core, edit)["frame"])
    assert rows["REQUIRES-COMPLETE"] == "PASS"
    assert set(_held(rows)) == CONSTRUCTS


def test_a_unit_test_that_reaches_the_shop_directly_breaks_the_requires_row(
    release_core: Path,
) -> None:
    """The retired guarantee of the tests' external scope: a suite reaches the product only through
    the grants of its node (the shared builders). Here the grant is absent, across two parts."""
    edit = {
        "path": "tests/unit/test_entities.py",
        "append": "\nfrom shop.model.entities import Money\n",
    }
    result = _plant(release_core, edit)
    rows = _rows(result["frame"])
    assert rows["REQUIRES-COMPLETE"] == "FAIL"
    [finding] = result["frame"]["details"]["REQUIRES-COMPLETE"]
    assert (finding["source"], finding["target"], finding["cause"]) == (
        "tests.unit.test_entities",
        "shop.model.entities",
        "undeclared component dependency",
    )
    assert set(_held(rows)) - {"REQUIRES-COMPLETE"} == CONSTRUCTS
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_the_shop_cannot_import_its_tests(release_core: Path) -> None:
    """The product never depends on its tests: three rows read the one import, each by its own
    cause (an undeclared dependency, a missing publication, a cycle with the shared builders)."""
    edit = {
        "path": "shop/model/entities.py",
        "old": "from typing import TypedDict\n",
        "new": "from typing import TypedDict\n\nfrom tests.support import orders\n",
    }
    frame = _plant(release_core, edit)["frame"]
    details = frame["details"]
    assert {rule: frame["rules"][rule][1] for rule in details} == {
        "COMPONENT-NO-CYCLES": "FAIL",
        "INTERFACE-BOUNDARY": "FAIL",
        "REQUIRES-COMPLETE": "FAIL",
    }
    [cycle] = details["COMPONENT-NO-CYCLES"]
    assert cycle["source"] == "model -> support"
    [door] = details["REQUIRES-COMPLETE"]
    assert (door["source"], door["target"]) == ("shop.model.entities", "tests.support")


def test_a_file_beside_the_three_suites_breaks_the_tests_root_layout(release_core: Path) -> None:
    edit = {"path": "tests/stray.py", "append": "VALUE = 1\n"}
    frame = _plant(release_core, edit)["frame"]
    assert frame["rules"]["TESTS-ROOT-LAYOUT"][1] == "FAIL"
    [finding] = frame["details"]["TESTS-ROOT-LAYOUT"]
    assert (finding["source"], finding["target"]) == ("tests", "tests.stray")
    # Per rule: the stray file belongs to the part node, so the assignment rule stays PASS.
    assert frame["rules"]["TESTS-ASSIGNMENT-COMPLETE"][1] == "PASS"


@pytest.mark.parametrize("part", ["shop/archkeel.toml", "tests/archkeel.toml"])
def test_any_part_config_names_the_same_system(release_core: Path, part: str) -> None:
    with fixture_tree(SHOP) as root:
        result = shop_verdict(release_core, root, part=part)
    assert _held(_rows(result["frame"])) == {
        **dict.fromkeys(CONSTRUCTS, "UNKNOWN"),
        "REQUIRES-COMPLETE": "UNKNOWN",
    }
