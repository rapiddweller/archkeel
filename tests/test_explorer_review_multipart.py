# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Part-qualified sites keep their owner without duplicating hierarchy nodes."""

import json
import sqlite3

import pytest

from archkeel.explorer.review.sites import _collect_sites
from archkeel.explorer.verification.results import scoped_gaps


def test_qualified_sites_use_only_unique_owners(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)

    def element(key, name, kind, parent, path="", part=None):
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,part,body) VALUES (?,?,?,?,?,?,?)",
            (key, name, kind, parent, path or None, part, json.dumps({"path": path, "part": part})),
        )

    element("component:a", "a", "component", "system")
    element("component:b", "b", "component", "system")
    element("module:a", "a.mod", "module", "component:a", "a.rs")
    element("module:b", "b.mod", "module", "component:b", "b.rs")
    element("part:a", "a.mod", "module", "system", "a.rs", "native")
    element("part:b", "b.mod", "module", "system", "b.rs", "native")
    body = {"source_module": "a.mod", "target_module": "b.mod", "symbol": "f", "evidence_ids": []}
    db.execute(
        "INSERT INTO relation(id,source,target,kind,body) VALUES (?,?,?,?,?)",
        ("site", "part:a", "part:b", "import_site", json.dumps(body)),
    )
    names = {"component:a": "a", "component:b": "b"}
    ids = {"a": ["component:a"], "b": ["component:b"]}
    components = {"component:a": {}, "component:b": {}}
    sites = _collect_sites(
        db, names, ids, "a", "b", "", None, False, components=components
    ).accesses
    assert len(sites) == 1
    assert sites[0]["source_component"] == "a" and sites[0]["target_component"] == "b"
    assert db.execute("SELECT parent FROM element WHERE id='part:a'").fetchone()[0] == "system"
    element("part:a2", "a.mod", "module", "system", "a.rs", "other")
    sites = _collect_sites(
        db, names, ids, "a", "b", "", None, False, components=components
    ).accesses
    assert sites == []


@pytest.mark.parametrize("second_owner", ["c", "system"])
def test_unresolved_same_name_does_not_choose_an_arbitrary_owner(
    second_owner: str, native_schema: str
) -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)
    for row in [
        ("a", "a", "component", "system"),
        ("b", "b", "component", "system"),
        ("c", "c", "component", "system"),
        ("source", "source", "module", "a"),
        ("b-shared", "shared", "module", "b"),
        ("c-shared", "shared", "module", second_owner),
    ]:
        db.execute("INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,?)", (*row, "{}"))
    body = {"source_module": "source", "target_module": "shared", "evidence_ids": []}
    db.execute(
        "INSERT INTO relation(id,source,target,kind,body) VALUES (?,?,?,?,?)",
        ("site", "source", None, "call", json.dumps(body)),
    )
    names = {"a": "a", "b": "b", "c": "c"}
    review = _collect_sites(
        db, names, {"a": ["a"]}, "a", "", "", None, False, components={name: {} for name in names}
    )
    assert len(review.accesses) == 1
    assert review.accesses[0]["target_component"] is None
    assert review.subject_owners[None, "shared"] is None


def test_gaps_need_exact_subject_or_evidence_in_the_same_part(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)
    db.executemany(
        "INSERT INTO gap(id,kind,part,subject,reason,body_json) "
        "VALUES (?,'example',?,'api','gap',?)",
        [
            ("1", "native", '{"subjects":["shared"]}'),
            ("2", "shell", '{"subjects":["shared"]}'),
            ("3", "native", '{"evidence_ids":["EVD-1"]}'),
            ("4", "shell", '{"evidence_ids":["EVD-1"]}'),
            ("5", "native", '{"subject":"api"}'),
        ],
    )
    owners = {("native", "shared"): "api", ("shell", "shared"): "other"}
    rows, unmatched = scoped_gaps(db, {("native", "EVD-1")}, owners, {"api"})
    assert [(row["gap_row_id"], row["part"]) for row in rows] == [("1", "native"), ("3", "native")]
    assert unmatched == 2
    assert scoped_gaps(db, set(), owners, set()) == ([], 3)
    all_rows, unmatched = scoped_gaps(db, set(), owners, None)
    assert len(all_rows) == 5 and unmatched == 3
    db.close()
