# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An aggregate retains only its explicitly evidenced part origins."""

from archkeel.explorer.records.origin import origin_locations


def test_aggregate_keeps_distinct_parts_and_refuses_ambiguous_evidence() -> None:
    origins = [
        {"id": "I-1", "part": "one", "evidence_ids": ["E-1"]},
        {"id": "I-2", "part": "two", "evidence_ids": ["E-2"]},
    ]
    locations = {"E-1": {"path": "a.py", "line": 1}, "E-2": {"path": "b.py", "line": 2}}

    def reference(path: str, line: int) -> str:
        return f"{path}:{line}"

    row = {"origin_facts": origins, "origin_facts_complete": True}
    found, incomplete = origin_locations(row, [], locations, ["one", "two"], reference)
    assert [(item["part"], item["evidence_id"]) for item in found] == [
        ("one", "E-1"),
        ("two", "E-2"),
    ]
    assert not incomplete
    origins[1]["evidence_ids"] = ["E-1"]
    raw = [{"evidence_id": "E-1", "reference": "a.py:1", "path": "a.py", "line": 1}]
    found, incomplete = origin_locations(row, raw, locations, ["one", "two"], reference)
    assert found == [] and incomplete
    origins[1]["evidence_ids"] = ["E-2"]
    origins[1]["id"] = "I-1"
    found, incomplete = origin_locations(row, [], locations, ["one", "two"], reference)
    assert found == [] and incomplete
    origins[1]["id"] = "I-2"
    origins[1]["part"] = "foreign"
    found, incomplete = origin_locations(row, [], locations, ["one", "two"], reference)
    assert [item["part"] for item in found] == ["one"] and incomplete
    origins[1].pop("part")
    found, incomplete = origin_locations(row, [], locations, ["one", "two"], reference)
    assert [item["part"] for item in found] == ["one"] and incomplete
    row["origin_facts_complete"] = False
    assert origin_locations(row, [], locations, ["one", "two"], reference)[1]


def test_system_parts_reach_origin_projection_in_memory() -> None:
    import json
    import sqlite3
    from pathlib import Path

    from archkeel.explorer.query.dispatch import populate

    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "system_parts": [{"id": "one", "title": "One"}, {"id": "two", "title": "Two"}],
        "locations": {
            "E-1": {"path": "src/archkeel/__init__.py", "line": 1},
            "E-2": {"path": "src/archkeel/__init__.py", "line": 2},
        },
        "edges": [
            {
                "id": "edge",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "evidence": [],
                "evidence_total": 2,
                "origin_facts": [
                    {"id": "I-1", "part": "one", "evidence_ids": ["E-1"]},
                    {"id": "I-2", "part": "two", "evidence_ids": ["E-2"]},
                ],
                "origin_facts_complete": True,
            }
        ],
    }
    db = sqlite3.connect(":memory:")
    populate(db, topology, Path.cwd())
    body = json.loads(db.execute("SELECT body FROM relation").fetchone()[0])
    assert [(item["part"], item["evidence_id"]) for item in body["evidence"]] == [
        ("one", "E-1"),
        ("two", "E-2"),
    ]
    assert not body.get("origin_evidence_incomplete", False)

    from archkeel.explorer.records.locations import relation_evidence

    relation = db.execute("SELECT id FROM relation").fetchone()[0]
    first = relation_evidence(db, {"relation": relation, "limit": 1})
    second = relation_evidence(
        db, {"relation": relation, "limit": 1, "cursor": first["next_cursor"]}
    )
    assert [first["items"][0]["part"], second["items"][0]["part"]] == ["one", "two"]
    assert first["total"] == first["evidence_total"] == 2
    assert second["next_cursor"] is None


def test_duplicate_fact_in_same_part_cannot_supply_a_link() -> None:
    row = {
        "origin_facts": [
            {"id": "I", "part": "one", "evidence_ids": ["E-1"]},
            {"id": "I", "part": "one", "evidence_ids": ["E-2"]},
        ],
        "origin_facts_complete": True,
    }
    locations = {"E-1": {"path": "a.py", "line": 1}, "E-2": {"path": "a.py", "line": 2}}
    refs = [
        dict(place, evidence_id=id, reference=f"a.py:{place['line']}")
        for id, place in locations.items()
    ]
    found, incomplete = origin_locations(
        row, refs, locations, ["one"], lambda path, line: f"{path}:{line}"
    )
    assert found == [] and incomplete


def test_distinct_facts_can_share_one_evidence_in_same_part() -> None:
    row = {
        "origin_facts": [
            {"id": "I-1", "part": "one", "evidence_ids": ["E"]},
            {"id": "I-2", "part": "one", "evidence_ids": ["E"]},
        ],
        "origin_facts_complete": True,
    }
    found, incomplete = origin_locations(
        row, [], {"E": {"path": "a.py", "line": 1}}, ["one"], lambda path, line: f"{path}:{line}"
    )
    assert len(found) == 1 and found[0]["part"] == "one" and not incomplete


def test_valid_combined_origin_keeps_evidence_pagination_in_memory() -> None:
    import json
    import sqlite3
    from pathlib import Path

    from archkeel.explorer.query.dispatch import populate
    from archkeel.explorer.records.locations import relation_evidence

    locations = {
        f"E-{line}": {"path": "src/archkeel/explorer/records/rows.py", "line": line}
        for line in range(1, 8)
    }
    origins = [{"id": "I-same", "part": "one", "evidence_ids": ["E-1", "E-2"]}]
    origins += [
        {"id": f"I-{line}", "part": "one", "evidence_ids": [f"E-{line}"]} for line in range(3, 8)
    ]
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "system_parts": [{"id": "one", "title": "One"}],
        "locations": locations,
        "edges": [
            {
                "id": "edge",
                "part": "one",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "evidence": [],
                "evidence_total": 7,
                "facts_truncated": True,
                "origin_facts": origins,
                "origin_facts_complete": True,
            }
        ],
    }
    db = sqlite3.connect(":memory:")
    populate(db, topology, Path.cwd())
    relation = db.execute("SELECT id FROM relation").fetchone()[0]
    first = relation_evidence(db, {"relation": relation, "limit": 2})
    second = relation_evidence(db, {"relation": relation, "cursor": first["next_cursor"]})
    assert [item["line"] for item in first["items"]] == [1, 2]
    assert [item["line"] for item in second["items"]] == [3, 4, 5, 6, 7]
    assert first["evidence_total"] == 7 and not first["evidence_truncated"]
    assert second["next_cursor"] is None
    assert json.loads(db.execute("SELECT body FROM relation").fetchone()[0])["id"] == relation
