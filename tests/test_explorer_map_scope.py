# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify the union of complete map pages and their underlying evidence."""

import sqlite3
from contextlib import closing
from pathlib import Path

import pytest

from archkeel.explorer_queries import populate, query, system_map_edges
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot


def test_scope_pages_keep_every_node_and_relation(tmp_path: Path) -> None:
    definitions = [
        {
            "id": f"f{i:03}",
            "kind": "function",
            "module": "inside",
            "qualified_name": f"inside.f{i:03}",
            "evidence_ids": [],
        }
        for i in range(220)
    ] + [
        {
            "id": name,
            "kind": "function",
            "module": "outside",
            "qualified_name": f"outside.{name}",
            "evidence_ids": [],
        }
        for name in ["external", *(f"extra{i:03}" for i in range(205))]
    ]
    calls = [
        {
            "id": f"site{i:03}",
            "source_module": "inside",
            "source_definition_id": f"f{i // 220:03}",
            "target_definition_id": f"f{i % 220:03}",
            "status": "resolved",
            "expression": f"f{i % 220:03}()",
            "targets": [f"inside.f{i % 220:03}"],
            "evidence_ids": [],
        }
        for i in range(601)
    ]
    calls += [
        dict(calls[0], id="out", target_definition_id="external"),
        dict(calls[0], id="in", source_module="outside", source_definition_id="external"),
        dict(calls[0], id="open", target_definition_id=None, status="unresolved", targets=[]),
    ]
    calls += [
        dict(calls[0], id=f"zzboundary{i:03}", target_definition_id=f"extra{i:03}")
        for i in range(205)
    ]
    topology = {
        "version": 1,
        "system_parts": [{"id": "first", "title": "First"}, {"id": "second", "title": "Second"}],
        "components": [{"id": owner, "name": owner, "parent": None} for owner in ("A", "B")],
        "modules": [
            {
                "name": name,
                "component": owner,
                "path": name + ".rs",
                "part": part,
                "language": "rust",
            }
            for name, owner, part in (("inside", "A", "first"), ("outside", "B", "second"))
        ],
        "edges": [],
        "explorer": [{"language": "python", "symbols": definitions, "calls": calls}],
    }
    path = tmp_path / "scope.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    args = {"parent": "module:inside", "view": "hierarchy"}
    paged = {key: {} for key in ("items", "groups", "stubs", "edges")}
    cursor = ""
    while True:
        page = query(path, tmp_path, "map", args | {"cursor": cursor, "limit": 200})
        assert page["total"] == 220
        assert page["edge_total"] == 809
        assert page["stub_total"] == 206
        assert bool(page["next_cursor"]) != page["scope_complete"]
        for key, records in paged.items():
            assert len(page[key]) <= 200
            for row in page[key]:
                assert row["id"] not in records
                records[row["id"]] = row
        if not page["next_cursor"]:
            break
        cursor = page["next_cursor"]
    assert set(paged["items"]) == {
        "definition:" + row["id"] for row in definitions if row["module"] == "inside"
    }
    assert set(paged["stubs"]) == {
        "definition:" + row["id"] for row in definitions if row["module"] == "outside"
    }
    assert all(row["language"] == "rust" for row in paged["items"].values())
    assert set(paged["edges"]) == {"relation:call:" + row["id"] for row in calls}
    external = paged["stubs"]["definition:external"]
    assert external["stub"] and external["parent"] == "module:outside"
    assert [row["id"] for row in external["context"]] == [
        "part:second",
        "component:B",
        "module:outside",
    ]
    for relation, endpoint in (("out", "target"), ("in", "source")):
        assert paged["edges"]["relation:call:" + relation][endpoint] == external["id"]
    assert paged["edges"]["relation:call:open"]["target"] is None
    with pytest.raises(ValueError, match="invalid map cursor"):
        query(path, tmp_path, "map", args | {"cursor": cursor, "parent": "part:first"})

    part = query(path, tmp_path, "map", {"parent": "part:first", "view": "hierarchy"})
    assert [row["id"] for row in part["items"]] == ["component:A"]
    outbound = next(edge for edge in part["edges"] if edge["target"] == external["id"])
    listed = query(path, tmp_path, "relations", {"aggregate": outbound["aggregate_id"]})
    assert listed["count"] == 1 and listed["items"][0]["id"] == "relation:call:out"


def test_overlapping_imports_keep_separate_counts_and_evidence(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "components": [{"id": name, "name": name, "parent": None} for name in ("A", "B")],
        "modules": [
            {"name": "a", "path": "a.rs", "component": "A"},
            {"name": "b", "path": "b.rs", "component": "B"},
        ],
        "edges": [{"id": "model", "source": "a", "target": "b", "resolution": "resolved"}],
        "explorer": [
            {
                "part": "core",
                "language": "rust",
                "imports": [
                    {
                        "id": "site",
                        "source_module": "a",
                        "target_module": "b",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": ["E1"],
                    }
                ],
            }
        ],
        "locations": {"E1": {"path": "a.rs", "line": 1}},
    }
    identity = SnapshotIdentity("rev", "contract", "tree")
    path = tmp_path / (identity.key() + ".sqlite3")
    historic = tmp_path / (identity.key(18) + ".sqlite3")

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path)

    def project_in_transaction(db: sqlite3.Connection):
        assert db.in_transaction
        return system_map_edges(db)

    publish_snapshot(
        path,
        identity,
        build,
        "UNKNOWN",
        system_edges=project_in_transaction,
    )
    legacy = tmp_path / "historic.sqlite"
    publish_snapshot(legacy, identity, build, "UNKNOWN")
    with closing(sqlite3.connect(legacy)) as db:
        db.execute("PRAGMA user_version=18")
        db.execute("CREATE TABLE unrelated_extension(body TEXT)")
    legacy.rename(historic)

    published_pages = []
    for snapshot, mode in ((path, "published"), (historic, "live")):
        cursor = ""
        pages = []
        while True:
            page = query(snapshot, tmp_path, "map", {"limit": 1, "cursor": cursor})
            assert page["coverage"]["system_map_projection"] == mode
            cursor = page.pop("next_cursor")
            page.pop("snapshot")
            page["coverage"].pop("system_map_projection")
            pages.append(page)
            if cursor is None:
                break
        published_pages.append(pages)
    assert published_pages[0] == published_pages[1]
    edges = [edge for page in published_pages[0] for edge in page["edges"]]
    assert {(edge["kind"], edge["count"]) for edge in edges} == {
        ("import", 1),
        ("import_site", 1),
    }
    for edge in edges:
        listed = query(path, tmp_path, "relations", {"aggregate": edge["aggregate_id"]})
        assert [row["kind"] for row in listed["items"]] == [edge["kind"]]
        assert listed["origin_counts"][0]["kind"] == edge["kind"]
    site = next(edge for edge in edges if edge["kind"] == "import_site")
    [site] = query(path, tmp_path, "relations", {"aggregate": site["aggregate_id"]})["items"]
    assert site["evidence_ids"] == ["E1"]
    assert query(path, tmp_path, "evidence", {"relation": site["id"]})["items"][0]["path"] == "a.rs"
