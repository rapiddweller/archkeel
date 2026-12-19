# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Use only explicit premise and window links from a published frame."""

import json
import sqlite3
from pathlib import Path

import pytest
from store_fixture import apply_frame_overrides, insert_test_element
from studio_dataset import topology
from test_explorer_review_drilldown import _pub

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.verification.finding import VerdictRows


@pytest.fixture(scope="session")
def studio_assets() -> None:
    return


def test_oversized_hold_does_not_block_later_rows(tmp_path: Path) -> None:
    rationale = "Limit file size. " * 1100
    holds = [{"kind": "other", "reason": str(i), "gap_ids": []} for i in range(101)]
    holds.insert(50, {"kind": "other", "reason": "x" * 17000, "gap_ids": ["large"]})
    holds.insert(51, {"kind": "other", "reason": "many", "gap_ids": [f"G{i}" for i in range(800)]})

    def store(db: sqlite3.Connection) -> None:
        frame = {
            "rule_rationales": {"R": rationale},
            "engineering": {"R": {"complete": False, "holds": holds, "sites": []}},
        }
        apply_frame_overrides(db, frame)

    snap = _pub(
        tmp_path,
        "large.sqlite",
        topology([], 3, part=False),
        VerdictRows("UNKNOWN", 1, 0, 0, "d", {}, (), (), {}),
        store,
    )
    args = {"view": "contract", "section": "engineering", "rule": "R", "limit": 25}
    cursor = ""
    rows = []
    detail_row = ""
    while True:
        page = query(snap, tmp_path, "engineering_review", args | {"cursor": cursor})
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        for row in page["items"]:
            if row.get("detail_truncated"):
                detail_row = row["detail_row"]
                parts = []
                detail_cursor = ""
                while True:
                    detail = query(
                        snap,
                        tmp_path,
                        "engineering_review",
                        args | {"detail_row": row["detail_row"], "detail_cursor": detail_cursor},
                    )
                    assert len(json.dumps(detail).encode()) <= ANSWER_BYTES
                    parts.append(detail["text"])
                    detail_cursor = detail["next_cursor"]
                    if not detail_cursor:
                        break
                row = json.loads("".join(parts))
            rows.append(row)
        assert page["truncated"] == (len(rows) < page["total"])
        if not page["truncated"]:
            break
        cursor = page["next_cursor"]
        assert cursor and len(rows) <= page["total"]
    assert len(rows) == page["total"] == 903
    assert rows[0]["rationale"] == rationale
    assert {row["reason"] for row in rows if row.get("kind") == "engineering hold"} == {
        hold["reason"] for hold in holds
    }
    assert [row["gap_ids"][0] for row in rows if row.get("reason") == "many"] == [
        f"G{i}" for i in range(800)
    ]
    assert [row["reason"] for row in rows if row.get("reason", "").isdecimal()] == [
        str(i) for i in range(101)
    ]
    with pytest.raises(ValueError, match="cursor"):
        query(
            snap, tmp_path, "engineering_review", args | {"rule": "other", "detail_row": detail_row}
        )


def test_missing_inventory_stays_visible_under_a_rule_filter(tmp_path: Path) -> None:
    hold = {
        "kind": "reply_refused",
        "reason": "missing input: no valid collector reply",
        "gap_ids": [],
    }

    def store(db: sqlite3.Connection) -> None:
        frame = {"engineering_unavailable": hold, "verification": {"rules": [], "gaps": []}}
        apply_frame_overrides(db, frame)

    snap = _pub(
        tmp_path,
        "missing.sqlite",
        topology([], 3, part=False),
        VerdictRows("UNKNOWN", 1, 0, 0, "d", {}, (), (), {}),
        store,
    )
    args = {"view": "contract", "section": "engineering", "rule": "PYTHON-DEFAULT/app/getattr"}
    page = query(snap, tmp_path, "engineering_review", args)
    assert page["engineering_unavailable"] == hold
    assert not page["items"] and page["total"] == 0 and not page["truncated"]


def test_engineering_pages_keep_coverage_sites_and_sources_apart_from_decisions(
    tmp_path: Path,
) -> None:
    data = topology([], 3, part=False)
    data["modules"] = [{"name": "m", "path": "m.py", "component": "flat-1"}]
    reference = location_reference("m.py", 1)

    def store(db: sqlite3.Connection) -> None:
        db.execute("UPDATE source_file SET digest=? WHERE path=?", ("digest", "m.py"))
        frame = {
            "verification": {"rules": [{"id": "R", "status": "FAIL"}]},
            "rule_rationales": {"getattr": "Avoid dynamic access.", "R": "Unrelated."},
            "engineering": {
                "getattr": {
                    "complete": False,
                    "holds": [{"kind": "other", "reason": "missing input", "gap_ids": ["G"]}],
                    "sites": [{"fact_ids": ["F"], "evidence": ["E"], "source": "m"}],
                },
                "hasattr": {
                    "complete": True,
                    "holds": [],
                    "sites": [],
                    "files": {
                        "selected": 3,
                        "read": 3,
                        "by_component": {"flat-1": 2},
                        "unattributed": 1,
                    },
                },
            },
            "locations": {"E": {"path": "m.py", "line": 1}},
        }
        apply_frame_overrides(db, frame)

    snap = _pub(
        tmp_path,
        "engineering.sqlite",
        data,
        VerdictRows("FAIL", 1, 0, 0, "d", {}, (), (), {}),
        store,
    )

    def read(**args):
        return query(snap, tmp_path, "engineering_review", {"view": "contract", **args})

    options = {"section": "engineering", "rule": "getattr", "limit": 1}
    first = read(**options)
    assert first["total"] == 3 and first["truncated"]
    assert first["items"] == [
        {"kind": "engineering coverage", "rule": "getattr", "complete": False}
    ]
    second = read(**options, cursor=first["next_cursor"])
    assert second["items"][0]["kind"] == "engineering hold"
    assert second["items"][0]["gap_ids"] == ["G"]
    third = read(**options, cursor=second["next_cursor"])
    assert third["total"] == 3 and third["next_cursor"] is None
    assert third["items"][0]["kind"] == "engineering observation"
    assert third["items"][0]["fact_ids"] == ["F"]
    assert third["items"][0]["source_references"] == [reference]
    assert "status" not in third["items"][0]
    assert read(section="engineering")["total"] == 4
    assert first["rationales"] == {"getattr": "Avoid dynamic access."}
    assert third["rationales"] == {"getattr": "Avoid dynamic access."}
    covered = {
        "kind": "engineering coverage",
        "rule": "hasattr",
        "complete": True,
        "files_selected": 3,
        "files_read": 3,
        "files_unattributed": 1,
    }
    assert read(section="engineering", rule="hasattr")["items"] == [covered]
    # The filter keeps each rule's coverage and holds, so zero hits differ from no measurement.
    in_one = read(section="engineering", component="flat-1")["items"]
    assert [i["kind"] for i in in_one] == [
        "engineering coverage",
        "engineering hold",
        "engineering observation",
        "engineering coverage",
    ]
    assert in_one[2] == third["items"][0]
    # One read file has no unique owner, so the component count is not proven complete.
    assert in_one[3] == covered | {"component_files": 2, "component_proven": False}
    empty = read(section="engineering", rule="hasattr", component="flat-2")
    assert empty["items"] == [covered | {"component_files": 0, "component_proven": False}]
    assert read(section="engineering", component="flat-2")["total"] == 3
    with pytest.raises(ValueError, match="cursor"):
        read(rule="getattr", cursor=first["next_cursor"])


def test_basis_and_impact_keep_distinct_links_and_scope(tmp_path: Path) -> None:
    data = topology([], 3, part=False)
    data["modules"] = [{"name": "m", "path": "m.py", "component": "flat-1"}]
    data["components"][1]["parent"] = "flat-0"
    decision = {"pattern_id": "D", "premise_id": "P"}
    frame = {
        "premises": {
            "R": [
                {"subject": "P", "approval": {"premise_id": "P"}},
                {"kind": "exact_source", "subject": "m.read"},
                {
                    "kind": "external_user",
                    "subject": "app.api:serve",
                    "external_review": {"digest": "b" * 64},
                },
            ]
        },
        "rule_windows": {"R": {"ids": ["W", "unlocated"], "count": 3}},
        "rule_holds": {
            "S": [{"kind": "other", "reason": "missing", "gap_ids": ["G", "absent", "ambiguous"]}]
        },
        "verification": {
            "gaps": [
                {"id": "G", "reason": "dynamic loader", "locations": [{"path": "m.py", "line": 2}]},
                {"id": "ambiguous", "reason": "one"},
                {"id": "ambiguous", "reason": "two"},
            ],
            "rules": [{"id": "R", "status": "CONDITIONAL_PASS"}, {"id": "S", "status": "FAIL"}],
            "windows": [
                {
                    "id": key,
                    "rule": "S",
                    "open": not approval,
                    "approval": approval,
                    "locations": [{"path": "m.py", "line": 2}],
                }
                for key, approval in [("W", decision), ("O", None)]
            ],
        },
    }

    def store(db: sqlite3.Connection) -> None:
        db.execute("UPDATE source_file SET digest=? WHERE path=?", ("digest", "m.py"))
        entries = [
            ("flat-1", "types.Row"),
            ("flat-1", "types.Row"),
            ("flat-1", None),
            ("flat-2", "types.Row"),
        ]
        for index, (source, key) in enumerate(entries):
            body = {
                "id": f"V{index}",
                "source_component": source,
                "components": [source],
                "contract_declaration": key,
                "target": f"field {index}",
                "locations": [{"path": "m.py", "line": index + 1}],
            }
            db.execute(
                "INSERT INTO violation(id,rule,finding_id,status,source_component,target,"
                "contract_declaration,body_json) "
                "VALUES (?, 'S', ?, 'FAIL', ?, ?, ?, ?)",
                (str(index), body["id"], source, body["target"], key, json.dumps(body)),
            )
        insert_test_element(db, "definition:f", "m.read", "function", "module:m")
        insert_test_element(db, "definition:g", "app.api:serve", "function", "module:m")
        apply_frame_overrides(db, frame)
        for seq, premise in enumerate(frame["premises"]["R"]):
            db.execute(
                "INSERT INTO rule_premise VALUES (?,?,?,?,?)",
                ("R", seq, premise.get("subject"), premise.get("kind"), json.dumps(premise)),
            )
        hold = frame["rule_holds"]["S"][0]
        db.execute(
            "INSERT INTO rule_hold VALUES (?,?,?,?,?,?)",
            ("S", 0, hold["kind"], hold["reason"], json.dumps(hold["gap_ids"]), 3),
        )
        for window in frame["verification"]["windows"]:
            db.execute(
                "INSERT INTO verification_window VALUES (?,?,?,?,?,?,?,?,?)",
                (
                    "S",
                    window["id"],
                    "",
                    None,
                    None,
                    "m.py",
                    2,
                    int(window["approval"] is not None),
                    json.dumps(window),
                ),
            )
        gap = frame["verification"]["gaps"][0]
        db.execute(
            "INSERT INTO gap VALUES (?,?,?,?,?,?,?,?)",
            ("G", "unknown", None, "", gap["reason"], None, None, json.dumps(gap)),
        )
        db.execute("INSERT INTO gap_location VALUES (?,?,?,?,?,?)", ("G", 0, "m.py", 2, None, None))

    path = _pub(
        tmp_path, "scope.sqlite", data, VerdictRows("FAIL", 1, 0, 0, "d", {}, (), (), {}), store
    )

    def read(**args):
        return query(path, tmp_path, "engineering_review", {"view": "contract", **args})

    affected = read(component="flat-0", declaration="types.Row", rule="S", limit=1)
    assert affected["total"] == 2 and affected["truncated"]
    assert affected["items"][0]["subject"] == "V0"
    assert affected["items"][0]["source_references"] == [location_reference("m.py", 1)]
    more = read(
        component="flat-0", declaration="types.Row", rule="S", cursor=affected["next_cursor"]
    )
    assert not more["truncated"]
    assert more["items"][0]["reason"] == "field 1"
    assert more["items"][0]["locations"] == [{"path": "m.py", "line": 2}]
    assert "source_references" not in more["items"][0]
    assert read(rule="R", declaration="types.Row")["total"] == 0
    assert [i["subject"] for i in read(rule="S", limit=25)["items"] if i["kind"] == "finding"] == [
        "V0",
        "V1",
        "V3",
    ]
    impact = read(declaration="D")
    assert {item["rule"] for item in impact["items"]} == {"R", "S"}
    assert any(i["rule"] == "R" and i["window_rule"] == "S" for i in impact["items"])
    basis = read(rule="R", limit=25)["items"]
    assert any(item["kind"] == "window inventory" for item in basis)
    assert any(item["kind"] == "premise" and item["premise"] == "P" for item in basis)
    assert {"kind": "window", "window": "unlocated", "rule": "R"} in basis
    assert any(item.get("window") == "W" and item["path"] == "m.py" for item in basis)
    holds = {i["gap"]: i for i in read(rule="S")["items"] if i["kind"] == "hold"}
    assert set(holds) == {"G", "absent", "ambiguous"}
    assert holds["G"]["reason"] == "missing"
    assert holds["G"]["gap_reason"] == "dynamic loader"
    assert holds["G"]["locations"] == [{"path": "m.py", "line": 2}]
    assert "gap_reason" not in holds["absent"]
    assert "gap_reason" not in holds["ambiguous"]
    assert any(item.get("window") == "O" for item in read(component="flat-0")["items"])
    scope = read(component="flat-0", limit=25)["items"]
    assert any(item.get("subject") == "m.read" for item in scope)
    for rows in (basis, scope):
        assert any(
            i.get("premise_kind") == "external_user"
            and i["subject"] == "app.api:serve"
            and i["premise"] == "b" * 64
            for i in rows
        )
    first = read(declaration="D", limit=1)
    assert first["truncated"] and first["untrusted"]
    with pytest.raises(ValueError, match="cursor"):
        read(rule="S", cursor=first["next_cursor"])


def test_ambiguous_gap_does_not_claim_a_reason() -> None:
    from archkeel.explorer.review.contract_basis import _links

    frame = {
        "rule_holds": {"S": [{"kind": "other", "reason": "missing", "gap_ids": ["ambiguous"]}]},
        "verification": {
            "gaps": [
                {"id": "ambiguous", "reason": "one"},
                {"id": "ambiguous", "reason": "two"},
            ]
        },
    }
    with sqlite3.connect(":memory:") as db:
        holds = [item for item in _links(db, frame, {}, {}) if item["kind"] == "hold"]
    assert holds == [{"kind": "hold", "rule": "S", "gap": "ambiguous", "reason": "missing"}]
