# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify the shop system with the tests part excluded from production evidence (AD-4099).

The tests part still has contract rules. A scope hold must not suppress a production finding.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT
from shop_system import SHOP_PART, TESTS_PART, shop_alone_verdict, shop_verdict

from tools.fixture_tree import fixture_tree

SHOP = ROOT / "fixtures/F-architecture"
# Production construct holds are still published when the whole system has a scope hold.
CONSTRUCT_HOLDS = {
    "CONSTRUCT-NO-ANY": "incomplete scope: the collector selected no source file",
    "CONSTRUCT-NO-PLACEHOLDER": "construct absence is not completely observed",
    "CONSTRUCT-NO-STRING-LITERAL-COMPARE": (
        "a written form can hide a site of string_literal_compare in shop.store.codec"
    ),
}
# A known conservative own-state window (AD-2260 rules 6 and 10, AD-2406): `OrderRepository` is
# named in other modules, so `self._root = root` is not proven own state. The window rule FAILs,
# the written rules keep their verdicts, and the fourth violation is intended by the door/window
# model.
WINDOW = {"WINDOWS-ACCEPTED": "FAIL"}
LINE_CONFORMITY = {"S8-CONFORMITY": "FAIL"}
OWN_STATE = "escaped_write: own-state not proven: the class is named in another module"
NO_PRODUCTION = "No production source files in scope after the test exclusion"
NO_RECEIPT = "the rule selects no module of the reply: no evaluator receipt exists"


def _the_own_state_window(frame: dict[str, Any]) -> None:
    """The one window of the shop, at its write: `shop/store/repository.py`, line 24."""
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert (window["file"], window["line"], window["cause"]) == (
        "shop/store/repository.py",
        24,
        OWN_STATE,
    )


# The operation signature transports Connection even in a type-checked import.
TYPE_ONLY = "    from shop.store.sqlite import Connection\n"


def _rows(frame: dict[str, Any]) -> dict[str, str]:
    return {rule: row[1] for rule, row in frame["rules"].items()}


def _plant(release_core: Path, *edits: dict[str, str]) -> dict[str, Any]:
    with fixture_tree(SHOP, list(edits) or None) as root:
        return shop_verdict(release_core, root)


def _hold_reasons(frame: dict[str, Any], rule: str) -> set[str]:
    return {hold["reason"] for hold in frame["rule_holds"][rule]}


def _assert_excluded_edit(release_core: Path, path: str, text: str) -> dict[str, str]:
    baseline = _plant(release_core)["frame"]
    frame = _plant(release_core, {"path": path, "append": text})["frame"]
    assert set(frame["excluded_sources"]) == set(baseline["excluded_sources"]) | {path}
    for key in ("rules", "rule_holds", "details", "collection_gaps"):
        assert frame[key] == baseline[key], key
    assert (
        frame["verification"]["access_conformance"]
        == baseline["verification"]["access_conformance"]
    )
    return _rows(baseline)


def test_the_clean_system_holds_only_what_the_instrument_cannot_decide(release_core: Path) -> None:
    result = _plant(release_core)
    frame = result["frame"]
    rows = _rows(frame)
    assert {rule: status for rule, status in rows.items() if status != "UNKNOWN"} == {
        **WINDOW,
        **LINE_CONFORMITY,
    }
    assert frame["details"].keys() == WINDOW.keys() | LINE_CONFORMITY.keys()
    [line_finding] = frame["details"]["S8-CONFORMITY"]
    assert (line_finding["source"], line_finding["target"]) == (
        "model.Line",
        "field unit_price: declared absent, measured public",
    )
    assert set(frame["excluded_sources"]) == {
        path.relative_to(SHOP).as_posix() for path in (SHOP / "tests").rglob("*.py")
    }
    assert {part["part"]: set(part["selected_files"]) for part in frame["coverage"]} == {
        "shop": {path.relative_to(SHOP).as_posix() for path in (SHOP / "shop").rglob("*.py")},
        "tests": set(),
    }
    [tests_gap] = [gap for gap in frame["collection_gaps"] if gap["part"] == "tests"]
    assert (tests_gap["kind"], tests_gap["reason"]) == ("collection_gap", NO_PRODUCTION)
    for rule in (
        "TESTS-ASSIGNMENT-COMPLETE",
        "TESTS-CONSTRUCT-NO-ANY",
        "TESTS-EXTERNAL-COMPLETE",
        "TESTS-ROOT-LAYOUT",
        "PYTHON-DEFAULT/tests/string_literal_compare",
    ):
        assert rows[rule] == "UNKNOWN"
        assert "incomplete scope: the collector selected no source file" in _hold_reasons(
            frame, rule
        )
        assert NO_RECEIPT in _hold_reasons(frame, rule)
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
    assert any(
        hold["kind"] == "signature.unmeasured" and "model.Line" in hold["reason"]
        for hold in frame["rule_holds"]["S8-CONFORMITY"]
    )
    assert any(
        hold["kind"] == "signature.unmeasured" and "support.OrderBuilder" in hold["reason"]
        for hold in frame["rule_holds"]["S8-CONFORMITY"]
    )
    for rule, cause in CONSTRUCT_HOLDS.items():
        reasons = _hold_reasons(frame, rule)
        assert any(cause in reason for reason in reasons), reasons
    assert "not measured" not in json.dumps(frame["explained"])
    assert frame["unknown_kinds"]["REQUIRES-COMPLETE"] == "scope_incomplete"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)  # the window FAILs


ANY = "from typing import Any\nitem: Any = None\n"


def test_a_construct_is_excluded_from_tests_and_fails_in_production(release_core: Path) -> None:
    baseline = _assert_excluded_edit(release_core, "tests/unit/probe.py", ANY)
    assert baseline["TESTS-CONSTRUCT-NO-ANY"] == "UNKNOWN"
    path = "shop/app/probe.py"
    result = _plant(release_core, {"path": path, "append": ANY})
    frame = result["frame"]
    rule_id = "CONSTRUCT-NO-ANY"
    assert _rows(frame) == {**baseline, rule_id: "FAIL"}
    [finding] = frame["details"][rule_id]
    assert finding["source"] == "shop.app.probe (any_annotation)"
    assert [frame["locations"][item]["path"] for item in finding["evidence"]] == [path]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_type_only_import_is_covered_while_unresolved_accesses_hold(release_core: Path) -> None:
    def covered_connection(frame: dict[str, Any]) -> list[dict[str, Any]]:
        return [
            item
            for item in frame["verification"]["access_conformance"]["items"]
            if item["verdict"] == "covered"
            and item["granted_operation"] == "shop.store.sqlite:Connection"
            and any(
                (frame["locations"][ev]["path"], frame["locations"][ev]["line"])
                == ("shop/app/orders.py", 16)
                for ev in item["evidence"]
            )
        ]

    baseline = _plant(release_core)["frame"]
    [covered] = covered_connection(baseline)
    assert covered["observed_binding"] == "shop.store.sqlite:Connection"
    edit = {"path": "shop/app/orders.py", "old": TYPE_ONLY, "new": "    pass\n"}
    frame = _plant(release_core, edit)["frame"]
    rows = _rows(frame)
    assert covered_connection(frame) == []
    reasons = _hold_reasons(frame, "REQUIRES-COMPLETE")
    assert not any("left 1 imports undecided" in r for r in reasons), reasons
    assert not any("member reads of the" in r for r in reasons), reasons
    # Without the import, the class of `connection` is not known, so the read of `path` is open.
    [added] = reasons - _hold_reasons(baseline, "REQUIRES-COMPLETE")
    assert "a restricted class declares this member" in added
    [held] = [
        item
        for item in frame["verification"]["access_conformance"]["items"]
        if item["verdict"] == "undecided" and item["rule"] == "REQUIRES-COMPLETE"
    ]
    assert "`path`" in held["reason"]
    place = frame["locations"][held["evidence"][0]]
    assert (place["path"], place["line"]) == ("shop/app/orders.py", 38)
    assert rows["REQUIRES-COMPLETE"] == "UNKNOWN"
    assert rows == _rows(baseline)
    # Without the excluded tests part, only this open access decides the rule.
    for edits, status in ([], "PASS"), ([edit], "UNKNOWN"):
        with fixture_tree(SHOP, edits or None) as root:
            alone = shop_alone_verdict(release_core, root)["frame"]
        assert _rows(alone)["REQUIRES-COMPLETE"] == status, _hold_reasons(
            alone, "REQUIRES-COMPLETE"
        )


@pytest.mark.parametrize(
    ("node", "member", "source", "target"),
    [
        ("app", "total", "shop.app.orders", "shop.model.entities:uses:Order.total"),
        ("app", "path", "shop.app.orders", "shop.store.sqlite:uses:Connection.path"),
        ("render", "lines", "shop.render.text", "shop.model.entities:uses:Order.lines"),
    ],
)
def test_a_used_member_without_a_grant_fails_requires(
    release_core: Path, node: str, member: str, source: str, target: str
) -> None:
    """Negative control: a method and two fields that the consumer uses without a grant."""
    path = f"shop/{node}/.archkeel.json"
    contract = json.loads((SHOP / path).read_text(encoding="utf-8"))
    [used] = [
        used
        for grant in contract["requires"]
        for used in grant.get("uses", [])
        if member in used["members"]
    ]
    used["members"].remove(member)
    old = (SHOP / path).read_text(encoding="utf-8")
    frame = _plant(release_core, {"path": path, "old": old, "new": json.dumps(contract)})["frame"]
    assert _rows(frame)["REQUIRES-COMPLETE"] == "FAIL"
    [finding] = frame["details"]["REQUIRES-COMPLETE"]
    assert (finding["source"], finding["target"]) == (source, target)


def test_an_undeclared_import_is_excluded_from_tests_and_fails_in_production(
    release_core: Path,
) -> None:
    import_money = "\nfrom shop.model.entities import Money\n"
    baseline = _assert_excluded_edit(release_core, "tests/unit/test_entities.py", import_money)
    path = "shop/cli/main.py"
    result = _plant(release_core, {"path": path, "append": import_money})
    frame = result["frame"]
    assert _rows(frame) == {**baseline, "DEP-CLI-NO-MODEL": "FAIL", "REQUIRES-COMPLETE": "FAIL"}
    [finding] = frame["details"]["REQUIRES-COMPLETE"]
    assert (finding["source"], finding["target"], finding["cause"]) == (
        "shop.cli.main",
        "shop.model.entities",
        "undeclared component dependency",
    )
    assert [frame["locations"][ev]["path"] for ev in finding["evidence"]] == [path]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_the_shop_cannot_import_its_tests(release_core: Path) -> None:
    path = "shop/model/entities.py"
    frame = _plant(release_core, {"path": path, "append": "\nfrom tests.support import orders\n"})[
        "frame"
    ]
    assert "tests/support/orders.py" in frame["excluded_sources"]
    rows = _rows(frame)
    assert {rule: status for rule, status in rows.items() if status != "UNKNOWN"} == {
        **WINDOW,
        **LINE_CONFORMITY,
        "EXTERNAL-COMPLETE": "FAIL",
    }
    [finding] = frame["details"]["EXTERNAL-COMPLETE"]
    assert (finding["source"], finding["target"], finding["cause"]) == (
        "shop.model.entities",
        "tests.support",
        "undeclared external dependency",
    )
    assert [frame["locations"][ev]["path"] for ev in finding["evidence"]] == [path]
    assert "incomplete scope: the collector selected no source file" in _hold_reasons(
        frame, "REQUIRES-COMPLETE"
    )


def test_an_import_into_production_internals_keeps_all_findings(release_core: Path) -> None:
    path = "shop/model/entities.py"
    frame = _plant(release_core, {"path": path, "append": "\nfrom shop.store import codec\n"})[
        "frame"
    ]
    details = frame["details"]
    rows = _rows(frame)
    assert {rule: status for rule, status in rows.items() if status != "UNKNOWN"} == {
        "COMPONENT-NO-CYCLES": "FAIL",
        "DEP-MODEL-NO-STORE": "FAIL",
        "INTERFACE-BOUNDARY": "FAIL",
        "REQUIRES-COMPLETE": "FAIL",
        **WINDOW,
    }
    [cycle] = details["COMPONENT-NO-CYCLES"]
    assert (cycle["source"], cycle["target"], cycle["cause"]) == (
        "model -> store",
        "model",
        "dependency cycle",
    )
    assert path in {frame["locations"][ev]["path"] for ev in cycle["evidence"]}
    for rule, cause in (
        ("DEP-MODEL-NO-STORE", "forbidden dependency"),
        ("INTERFACE-BOUNDARY", "missing provider publication"),
        ("REQUIRES-COMPLETE", "undeclared component dependency"),
    ):
        [finding] = details[rule]
        assert (finding["source"], finding["target"], finding["cause"]) == (
            "shop.model.entities",
            "shop.store.codec",
            cause,
        )
        assert [frame["locations"][ev]["path"] for ev in finding["evidence"]] == [path]


def test_a_stray_file_is_excluded_from_tests_and_fails_the_production_layout(
    release_core: Path,
) -> None:
    contents = "VALUE = 1\n"
    baseline = _assert_excluded_edit(release_core, "tests/stray.py", contents)
    assert baseline["TESTS-ROOT-LAYOUT"] == baseline["TESTS-ASSIGNMENT-COMPLETE"] == "UNKNOWN"
    path = "shop/stray.py"
    frame = _plant(release_core, {"path": path, "append": contents})["frame"]
    assert _rows(frame) == {**baseline, "ROOT-LAYOUT": "FAIL"}
    [finding] = frame["details"]["ROOT-LAYOUT"]
    assert (finding["source"], finding["target"], finding["cause"]) == (
        "shop",
        "shop.stray",
        "child outside root layout",
    )
    assert [frame["locations"][ev]["path"] for ev in finding["evidence"]] == [path]


def test_any_part_config_names_the_same_system(release_core: Path) -> None:
    with fixture_tree(SHOP) as root:
        shop = shop_verdict(release_core, root, part=SHOP_PART)
        tests = shop_verdict(release_core, root, part=TESTS_PART)
    for result in (shop, tests):
        assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    for key in ("rules", "rule_holds", "details", "collection_gaps", "excluded_sources"):
        assert tests["frame"][key] == shop["frame"][key], key
