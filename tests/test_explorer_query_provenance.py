# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer evidence keeps the published origin and its coverage."""

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference


def _source_sites(db: sqlite3.Connection, path: str, count: int) -> None:
    db.execute("INSERT INTO source_file(file_id,path) VALUES (1,?)", (path,))
    db.executemany(
        "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
        [(line, location_reference(path, line), line) for line in range(1, count + 1)],
    )


def _site_rows(
    db: sqlite3.Connection, relation: str, rows: list[tuple[int, str, str | None]]
) -> None:
    db.executemany(
        "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id,part) VALUES (?,?,?,?,?)",
        [(relation, seq, line, key, part) for seq, (line, key, part) in enumerate(rows)],
    )


@pytest.mark.parametrize(
    ("published", "expected"),
    [([], [1]), (["site-1"], [1]), (["site-1", "site-2"], [1, 2])],
)
def test_import_evidence_uses_only_published_fact_ids(
    tmp_path: Path, published: list[str], expected: list[int], native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_sites(db, "a.py", 3)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,evidence_count,body) "
            "VALUES ('relation:component_import:edge','component:from','component:to',"
            "'import','resolved',4,?)",
            (json.dumps({"facts": [{"id": fact} for fact in published], "facts_truncated": True}),),
        )
        _site_rows(db, "relation:component_import:edge", [(1, "1", None)])
        for line in range(1, 4):
            site = f"site-{line}"
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
                "VALUES (?,'module:a','module:b','import_site','local',?,?)",
                (site, site, '{"evidence_class":"FACT"}'),
            )
            _site_rows(db, site, [(line, str(line), None)])
    first = query(
        path, tmp_path, "evidence", {"relation": "relation:component_import:edge", "limit": 1}
    )
    assert [row["line"] for row in first["items"]] == [1]
    assert first["evidence_truncated"]
    assert first["relation"]["facts_truncated"]
    assert first["relation"]["evidence"] == first["items"]
    assert (first["total"], first["evidence_total"]) == (len(expected), 4)
    if len(expected) > 1:
        page = query(
            path,
            tmp_path,
            "evidence",
            {"relation": "relation:component_import:edge", "cursor": first["next_cursor"]},
        )
        assert [row["line"] for row in page["items"]] == expected[1:]
        assert page["next_cursor"] is None
    else:
        assert first["next_cursor"] is None


@pytest.mark.parametrize(("complete", "missing"), [(True, False), (False, False), (True, True)])
def test_origin_evidence_uses_frame_ids_and_part(
    tmp_path: Path, complete: bool, missing: bool, native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    relation = 'relation:module_import:["one","edge"]'
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_sites(db, "a.rs", 6 if missing else 7)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,evidence_count,"
            "origin_incomplete,body) VALUES (?,'module:a','module:b','import','one','resolved',"
            "7,?,?)",
            (
                relation,
                not complete or missing,
                '{"facts":[{"id":"SITE-same","part":"one"}],"facts_truncated":true,"origin_facts":[]}',
            ),
        )
        _site_rows(
            db, relation, [(line, f"EVD-{line}", "one") for line in range(1, 7 if missing else 8)]
        )
    first = query(
        path,
        tmp_path,
        "evidence",
        {"relation": 'relation:module_import:["one","edge"]', "limit": 2},
    )
    assert [(row["evidence_id"], row["part"]) for row in first["items"]] == [
        ("EVD-1", "one"),
        ("EVD-2", "one"),
    ]
    assert first["evidence_total"] == 7
    assert first["evidence_truncated"] is (not complete or missing)
    second = query(
        path,
        tmp_path,
        "evidence",
        {"relation": 'relation:module_import:["one","edge"]', "cursor": first["next_cursor"]},
    )
    assert [(row["evidence_id"], row["part"]) for row in second["items"]] == [
        (f"EVD-{line}", "one") for line in range(3, 7 if missing else 8)
    ]
    assert second["next_cursor"] is None


@pytest.mark.parametrize(
    "fields",
    [
        {"origin_facts_complete": True},
        {"origin_facts": None, "origin_facts_complete": True},
        {"origin_facts": []},
        {"origin_facts": [], "origin_facts_complete": None},
        {"origin_facts": "invalid", "origin_facts_complete": True},
        {"origin_facts": [], "origin_facts_complete": "true"},
    ],
)
def test_invalid_origin_fields_never_fall_back(
    tmp_path: Path, fields: dict[str, object], native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_sites(db, "a.py", 2)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,evidence_count,"
            "origin_incomplete,body) VALUES ('relation:module_import:edge','module:a','module:b',"
            "'import','resolved',1,1,?)",
            (json.dumps({"facts": [{"id": "site"}], **fields}),),
        )
        _site_rows(db, "relation:module_import:edge", [(1, "a", None)])
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES ('local','module:a','module:b','import_site','local','site',?)",
            ('{"evidence_class":"FACT"}',),
        )
        _site_rows(db, "local", [(2, "b", None)])
    result = query(path, tmp_path, "evidence", {"relation": "relation:module_import:edge"})
    assert [item["line"] for item in result["items"]] == [1]
    assert result["total"] == result["evidence_total"] == 1
    assert result["evidence_truncated"] is True


def test_joined_edges_keep_duplicate_original_ids_separate(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_sites(db, "a.rs", 2)
        for line, part in enumerate(("one", "two"), 1):
            relation = f'relation:module_import:["{part}","EDGE-same"]'
            db.execute(
                "INSERT INTO relation(id,source,target,kind,part,resolution,edge_id,"
                "evidence_count,body) VALUES (?,'module:a','module:b','import',?,"
                "'resolved','EDGE-same',1,'{}')",
                (relation, part),
            )
            _site_rows(db, relation, [(line, f"EVD-{line}", part)])
    for line, part in enumerate(("one", "two"), 1):
        relation = f'relation:module_import:["{part}","EDGE-same"]'
        result = query(path, tmp_path, "evidence", {"relation": relation})
        assert result["relation"]["edge_id"] == "EDGE-same"
        assert [(item["line"], item["part"]) for item in result["items"]] == [(line, part)]
        assert result["evidence_truncated"] is False
