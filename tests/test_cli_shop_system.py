# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`fixtures/F-architecture` as one system: the shop part and the tests part, decided once.

The root contract holds every rule. Each plant changes one file and one rule changes its row, so
the tests read the rows of the rules, not the status of the run.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT
from shop_system import shop_verdict

from tools.fixture_tree import fixture_tree

SHOP = ROOT / "fixtures/F-architecture"
# The construct rows that still hold, each with the cause that the core gives. The other three
# construct rows (`DYNAMIC`, `ASSERT`, `BROAD-EXCEPT`) decide PASS. Since the join carries the
# construct evidence, no row reads "not measured" any more.
CONSTRUCTS = {
    "CONSTRUCT-NO-ANY": "a written form can hide a site of any_annotation in shop.app.orders",
    "CONSTRUCT-NO-PLACEHOLDER": "construct absence is not completely observed",
    "CONSTRUCT-NO-STRING-LITERAL-COMPARE": (
        "a written form can hide a site of string_literal_compare in shop.store.codec"
    ),
    "PYTHON-DEFAULT/tests/string_literal_compare": (
        "a written form can hide a site of string_literal_compare "
        "in tests.integration.test_place_order"
    ),
    "TESTS-CONSTRUCT-NO-ANY": (
        "a written form can hide a site of any_annotation in tests.integration.test_place_order"
    ),
}
# A known conservative own-state window (AD-2260 rules 6 and 10, AD-2406): `OrderRepository` is
# named in other modules, so `self._root = root` is not proven own state. The window rule FAILs,
# the written rules keep their verdicts, and the fourth violation is intended by the door/window
# model.
SIGNATURE = {"S8-CONFORMITY": "UNKNOWN"}
WINDOW = {"WINDOWS-ACCEPTED": "FAIL"}
OWN_STATE = "escaped_write: own-state not proven: the class is named in another module"


def _the_own_state_window(frame: dict[str, Any]) -> None:
    """The one window of the shop, at its write: `shop/store/repository.py`, line 24."""
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert (window["file"], window["line"], window["cause"]) == (
        "shop/store/repository.py",
        24,
        OWN_STATE,
    )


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
    frame = result["frame"]
    held = _held(_rows(frame))
    # The construct rows and the unresolved uses hold. The guarded import has a grant.
    assert held == {
        **dict.fromkeys(CONSTRUCTS, "UNKNOWN"),
        **SIGNATURE,
        "REQUIRES-COMPLETE": "UNKNOWN",
        **WINDOW,
    }
    _the_own_state_window(frame)
    summary = [
        item
        for item in frame["verification"]["access_conformance"]["items"]
        if any(
            frame["locations"][ev]["path"] == "shop/app/orders.py"
            and frame["locations"][ev]["line"] == 33
            for ev in item["evidence"]
        )
    ]
    assert {item["observed_binding"] for item in summary} == {
        "shop.store.repository:OrderRepository",
        "shop.store.repository:OrderRepository.load",
        "shop.model.entities:Order.total",
    }
    assert all(item["verdict"] == "covered" for item in summary)
    assert frame["unknown_kinds"]["S8-CONFORMITY"] == "undecided"
    assert any(h["kind"] == "signature.unmeasured" for h in frame["rule_holds"]["S8-CONFORMITY"])
    assert "model.Line" in frame["explained"]["S8-CONFORMITY"]
    for rule_id, cause in CONSTRUCTS.items():
        assert cause in frame["explained"][rule_id], frame["explained"][rule_id]
    assert "not measured" not in json.dumps(frame["explained"])
    assert frame["unknown_kinds"]["REQUIRES-COMPLETE"] == "no_receipt"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)  # the window FAILs
    assert {frame["rules"][r][1] for r in _construct_rules(frame)} == {"PASS", "UNKNOWN"}


def _construct_rules(frame: dict[str, Any]) -> list[str]:
    return [rule for rule, row in frame["rules"].items() if row[0] == "forbidden_construct"]


ANY = "from typing import Any\nitem: Any = None\n"


@pytest.mark.parametrize(
    ("path", "rule_id", "module"),
    [
        ("shop/app/probe.py", "CONSTRUCT-NO-ANY", "shop.app.probe"),
        ("tests/unit/probe.py", "TESTS-CONSTRUCT-NO-ANY", "tests.unit.probe"),
    ],
    ids=["shop-part", "tests-part"],
)
def test_a_construct_in_either_part_fails_its_own_rule_with_its_file(
    release_core: Path, path: str, rule_id: str, module: str
) -> None:
    """One plant for each part. The row of the part's rule moves from UNKNOWN to FAIL, and the
    site is the planted file. The rule of the other part keeps its hold."""
    result = _plant(release_core, {"path": path, "append": ANY})
    frame = result["frame"]
    assert frame["rules"][rule_id][1] == "FAIL"
    [finding] = frame["details"][rule_id]
    assert finding["source"] == f"{module} (any_annotation)"
    assert [frame["locations"][item]["path"] for item in finding["evidence"]] == [path]
    other = ({"CONSTRUCT-NO-ANY", "TESTS-CONSTRUCT-NO-ANY"} - {rule_id}).pop()
    assert frame["rules"][other][1] == "UNKNOWN"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_type_only_import_is_covered_while_unresolved_accesses_hold(release_core: Path) -> None:
    baseline = _plant(release_core)["frame"]
    assert any(
        item["verdict"] == "covered"
        and item["granted_operation"] == "shop.store.sqlite:Connection"
        and any(
            baseline["locations"][ev]["path"] == "shop/app/orders.py" for ev in item["evidence"]
        )
        for item in baseline["verification"]["access_conformance"]["items"]
    )
    edit = {"path": "shop/app/orders.py", "old": TYPE_ONLY, "new": "    pass\n"}
    frame = _plant(release_core, edit)["frame"]
    rows = _rows(frame)
    reasons = [h["reason"] for h in frame["rule_holds"]["REQUIRES-COMPLETE"]]
    assert not any("left 1 imports undecided" in r for r in reasons), reasons
    assert frame["rule_holds"]["REQUIRES-COMPLETE"] == baseline["rule_holds"]["REQUIRES-COMPLETE"]
    assert not any("collector states no member-access evidence" in r for r in reasons), reasons
    hold = "unresolved member reference cannot verify grant.uses"
    assert any(hold in r for r in reasons), reasons
    assert rows["REQUIRES-COMPLETE"] == "UNKNOWN"
    assert set(_held(rows)) == set(CONSTRUCTS) | set(SIGNATURE) | {"REQUIRES-COMPLETE"} | set(
        WINDOW
    )


def test_omitting_a_used_member_from_shop_app_grant_fails_requires(release_core: Path) -> None:
    """Negative control: multi-part member evidence catches undeclared Order.total use as FAIL."""
    app_node = SHOP / "shop/app/.archkeel.json"
    old_text = app_node.read_text(encoding="utf-8")
    new_text = old_text.replace('"members": [\n            "total"\n          ]', '"members": []')
    assert new_text != old_text
    planted = _plant(
        release_core, {"path": "shop/app/.archkeel.json", "old": old_text, "new": new_text}
    )
    frame = planted["frame"]
    assert _rows(frame)["REQUIRES-COMPLETE"] == "FAIL"
    assert any(
        finding["source"] == "shop.app.orders"
        and finding["target"] == "shop.model.entities:uses:Order.total"
        for finding in frame["details"]["REQUIRES-COMPLETE"]
    ), frame["details"]["REQUIRES-COMPLETE"]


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
    assert set(_held(rows)) - {"REQUIRES-COMPLETE"} == set(CONSTRUCTS) | set(SIGNATURE) | set(
        WINDOW
    )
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
        **WINDOW,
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
        **SIGNATURE,
        "REQUIRES-COMPLETE": "UNKNOWN",
        **WINDOW,
    }
