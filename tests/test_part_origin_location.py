# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Do not restore an unqualified location for a system origin."""

import sqlite3

from archkeel.explorer.records.locations import location_reference, relation_evidence
from archkeel.explorer.records.origin import origin_locations


def test_system_origin_without_part_stays_incomplete(native_schema: str) -> None:
    origin = {"origin_facts": [{"id": "I", "evidence_ids": ["E"]}], "origin_facts_complete": False}
    locations = {"E": {"path": "src/archkeel/__init__.py", "line": 1}}
    sites, incomplete = origin_locations(origin, [], locations, ["one", "two"], location_reference)
    assert sites == [] and incomplete

    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,origin_incomplete,body) "
            "VALUES ('edge','a','b','import','resolved',1,?)",
            (
                '{"origin_facts":[{"id":"I","evidence_ids":["E"]}],'
                '"origin_facts_complete":false,"evidence_total":1}',
            ),
        )
        page = relation_evidence(db, {"relation": "edge"})
    assert page["relation"]["evidence"] == []
    assert page["total"] == 0 and page["evidence_total"] == 1
    assert page["relation"]["origin_evidence_incomplete"] is True
    assert page["evidence_truncated"] is True


def test_legacy_unqualified_origin_remains_readable(native_schema: str) -> None:
    origin = {"origin_facts": [{"id": "I", "evidence_ids": ["E"]}], "origin_facts_complete": True}
    file = "src/archkeel/__init__.py"
    sites, incomplete = origin_locations(
        origin, [], {"E": {"path": file, "line": 1}}, None, location_reference
    )
    assert [item["evidence_id"] for item in sites] == ["E"]
    assert not incomplete

    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,?)", (file,))
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference(file, 1),),
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,evidence_count,body) "
            "VALUES ('edge','a','b','import','resolved',1,?)",
            (
                '{"origin_facts":[{"id":"I","evidence_ids":["E"]}],'
                '"origin_facts_complete":true,"evidence_total":1}',
            ),
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
            "VALUES ('edge',0,1,'E')"
        )
        page = relation_evidence(db, {"relation": "edge"})
    assert [item["evidence_id"] for item in page["relation"]["evidence"]] == ["E"]
    assert "part" not in page["items"][0]
    assert not page["relation"].get("origin_evidence_incomplete", False)
    assert page["evidence_total"] == 1 and not page["evidence_truncated"]
