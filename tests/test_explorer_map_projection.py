# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify map projection indexes, cleanup, and counter-example scopes."""

import sqlite3
from pathlib import Path

from store_fixture import populate, publish_snapshot

from archkeel.explorer.map.views import _projected, _projection, aggregate_relations
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


def test_projection_uses_temp_owner_index_without_automatic_index(tmp_path: Path) -> None:
    for rel in ("src/a.py", "src/b.py"):
        file = tmp_path / rel
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text("def f(): pass\n", encoding="utf-8")
    topology = {
        "version": 1,
        "system_parts": [{"id": "core", "title": "Core"}],
        "components": [
            {"id": "A", "name": "A", "parent": None, "part": "core", "layer": "Edge"},
            {"id": "B", "name": "B", "parent": None, "part": "core", "layer": "Core"},
        ],
        "modules": [
            {"name": "pkg.a", "path": "src/a.py", "component": "A"},
            {"name": "pkg.b", "path": "src/b.py", "component": "B", "part": "core"},
        ],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "part": "core",
                "files": [{"module": "pkg.a", "path": "src/a.py", "id": "file-a"}],
                "symbols": [
                    {
                        "id": "fa",
                        "kind": "function",
                        "module": "pkg.a",
                        "qualified_name": "pkg.a.f",
                        "evidence_ids": [],
                    },
                    {
                        "id": "fb",
                        "kind": "function",
                        "module": "pkg.b",
                        "qualified_name": "pkg.b.f",
                        "evidence_ids": [],
                    },
                ],
                "calls": [
                    {
                        "id": "c1",
                        "source_definition_id": "fa",
                        "source_module": "pkg.a",
                        "target_definition_id": "fb",
                        "expression": "f()",
                        "targets": ["pkg.b.f"],
                        "status": "resolved",
                        "candidates_truncated": False,
                        "evidence_ids": [],
                    }
                ],
            }
        ],
    }
    snap = tmp_path / "ro.sqlite3"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with sqlite3.connect(snap.resolve().as_uri() + "?mode=ro&immutable=1", uri=True) as db:
        db.execute("PRAGMA automatic_index=OFF")
        with _projection(db, "part:core", ["component:A", "component:B"], []) as sql:
            plan = [
                row[3]
                for row in db.execute(
                    "EXPLAIN QUERY PLAN "
                    + sql
                    + " SELECT source,target,kind,resolution FROM contributors"
                )
            ]
        assert any("SEARCH a USING COVERING INDEX _map_owners_id" in step for step in plan)
        assert any("SEARCH b USING COVERING INDEX _map_owners_id" in step for step in plan)
        assert not any("SCAN a" in step or "SCAN b" in step for step in plan)
        # Reused connection: consecutive calls and duplicate owner-id aliases both work cleanly.
        first = _projected(
            db,
            "part:core",
            "components",
            ["component:B"],
            [("alias:1", "module:pkg.a"), ("alias:2", "module:pkg.a")],
        )
        second = _projected(db, "part:core", "components", ["component:A", "component:B"], [])
        assert {(e["source"], e["target"], e["count"]) for e in first} == {
            ("alias:1", "component:B", 1),
            ("alias:2", "component:B", 1),
        }
        assert [(e["source"], e["target"], e["count"]) for e in second] == [
            ("component:A", "component:B", 1)
        ]
        agg = aggregate_relations(db, second[0]["aggregate_id"], "", 10)
        assert agg["total"] == 1 and agg["count"] == 1
        try:
            with _projection(db, "part:core", ["component:A"], []):
                raise RuntimeError("abort")
        except RuntimeError:
            pass
        leftover = db.execute(
            "SELECT name FROM sqlite_temp_master WHERE name='_map_owners'"
        ).fetchone()
        assert leftover is None


def test_projection_counter_examples_focus_hide_tests_discovery_and_empty(tmp_path: Path) -> None:
    empty = tmp_path / "empty.sqlite3"
    publish_snapshot(
        empty,
        SnapshotIdentity("rev", "contract", "empty"),
        lambda db: populate(
            db, {"version": 1, "components": [], "modules": [], "edges": []}, tmp_path
        ),
        "UNKNOWN",
    )
    assert query(empty, tmp_path, "map", {"view": "components"})["edges"] == []

    for rel in ("src/app.py", "tests/test_app.py"):
        file = tmp_path / rel
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text("def run(): pass\n", encoding="utf-8")
    discovery = {
        "version": 1,
        "observed_only": True,
        "components": [],
        "modules": [
            {"name": "app", "path": "src/app.py", "component": None},
            {"name": "tests.test_app", "path": "tests/test_app.py", "component": None},
        ],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "imports": [
                    {
                        "id": "imp-test",
                        "source_module": "tests.test_app",
                        "target_module": "app",
                        "resolution": "local",
                        "evidence_ids": [],
                    }
                ],
            }
        ],
    }
    disc_path = tmp_path / "discovery.sqlite3"
    publish_snapshot(
        disc_path,
        SnapshotIdentity("rev", "discovery", "source"),
        lambda db: populate(db, discovery, tmp_path),
        "UNKNOWN",
    )
    all_edges = query(disc_path, tmp_path, "map", {"view": "modules", "hide_tests": False})["edges"]
    hidden_edges = query(disc_path, tmp_path, "map", {"view": "modules", "hide_tests": True})[
        "edges"
    ]
    assert len(all_edges) == 1 and hidden_edges == []
    agg = query(disc_path, tmp_path, "relations", {"aggregate": all_edges[0]["aggregate_id"]})
    assert agg["total"] == 1

    focused_snap = tmp_path / "focus.sqlite3"
    layered = {
        "version": 1,
        "system_parts": [{"id": "main", "title": "Main"}],
        "components": [
            {"id": "A", "name": "A", "parent": None, "part": "main", "layer": "Edge"},
            {"id": "B", "name": "B", "parent": None, "part": "main", "layer": "Core"},
        ],
        "modules": [
            {"name": "a", "path": "src/app.py", "component": "A", "part": "main"},
            {"name": "b", "path": "tests/test_app.py", "component": "B", "part": "main"},
        ],
        "edges": [
            {"id": "e1", "source": "a", "target": "b", "resolution": "resolved", "part": "main"}
        ],
    }
    publish_snapshot(
        focused_snap,
        SnapshotIdentity("rev", "contract", "focus"),
        lambda db: populate(db, layered, tmp_path),
        "UNKNOWN",
    )
    comp_view = query(focused_snap, tmp_path, "map", {"parent": "part:main", "view": "components"})
    edge_group = next(g["id"] for g in comp_view["groups"] if g["name"] == "Edge")
    focused = query(
        focused_snap,
        tmp_path,
        "map",
        {"parent": "part:main", "view": "components", "focus": edge_group},
    )
    assert len(focused["edges"]) == 1
    assert focused["edges"][0]["source"] == edge_group
    agg_focus = query(
        focused_snap, tmp_path, "relations", {"aggregate": focused["edges"][0]["aggregate_id"]}
    )
    assert agg_focus["total"] == 1
