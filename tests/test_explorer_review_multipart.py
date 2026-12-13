# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Part-qualified sites keep their owner without duplicating hierarchy nodes."""

import json
import sqlite3

import pytest

from archkeel.explorer_review_sites import _collect_sites


def test_qualified_sites_use_only_unique_owners() -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(
        "CREATE TABLE element(id TEXT,name TEXT,kind TEXT,parent TEXT,body TEXT);"
        "CREATE TABLE relation(id TEXT,source TEXT,target TEXT,kind TEXT,body TEXT);"
    )

    def element(key, name, kind, parent, path="", part=None):
        db.execute(
            "INSERT INTO element VALUES (?,?,?,?,?)",
            (key, name, kind, parent, json.dumps({"path": path, "part": part})),
        )

    element("component:a", "a", "component", "system")
    element("component:b", "b", "component", "system")
    element("module:a", "a.mod", "module", "component:a", "a.rs")
    element("module:b", "b.mod", "module", "component:b", "b.rs")
    element("part:a", "a.mod", "module", "system", "a.rs", "native")
    element("part:b", "b.mod", "module", "system", "b.rs", "native")
    body = {"source_module": "a.mod", "target_module": "b.mod", "symbol": "f", "evidence_ids": []}
    db.execute(
        "INSERT INTO relation VALUES (?,?,?,?,?)",
        ("site", "part:a", "part:b", "import_site", json.dumps(body)),
    )
    names = {"component:a": "a", "component:b": "b"}
    ids = {"a": ["component:a"], "b": ["component:b"]}
    sites = _collect_sites(db, names, ids, "a", "b", "", None, False).accesses
    assert len(sites) == 1
    assert sites[0]["source_component"] == "a" and sites[0]["target_component"] == "b"
    assert db.execute("SELECT parent FROM element WHERE id='part:a'").fetchone()[0] == "system"
    element("part:a2", "a.mod", "module", "system", "a.rs", "other")
    sites = _collect_sites(db, names, ids, "a", "b", "", None, False).accesses
    assert sites == []


@pytest.mark.parametrize("second_owner", ["c", "system"])
def test_unresolved_same_name_does_not_choose_an_arbitrary_owner(second_owner: str) -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(
        "CREATE TABLE element(id TEXT,name TEXT,kind TEXT,parent TEXT,body TEXT);"
        "CREATE TABLE relation(id TEXT,source TEXT,target TEXT,kind TEXT,body TEXT);"
    )
    for row in [
        ("a", "a", "component", "system"),
        ("b", "b", "component", "system"),
        ("c", "c", "component", "system"),
        ("source", "source", "module", "a"),
        ("b-shared", "shared", "module", "b"),
        ("c-shared", "shared", "module", second_owner),
    ]:
        db.execute("INSERT INTO element VALUES (?,?,?,?,?)", (*row, "{}"))
    body = {"source_module": "source", "target_module": "shared", "evidence_ids": []}
    db.execute(
        "INSERT INTO relation VALUES (?,?,?,?,?)",
        ("site", "source", None, "call", json.dumps(body)),
    )
    names = {"a": "a", "b": "b", "c": "c"}
    sites = _collect_sites(db, names, {"a": ["a"]}, "a", "", "", None, False).accesses
    assert len(sites) == 1
    assert sites[0]["target_component"] is None
