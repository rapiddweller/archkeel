# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify map projection indexes, cleanup, and counter-example scopes."""

import sqlite3
from pathlib import Path

from studio_dataset import _new_studio_store

from archkeel.explorer.map.views import _projected, _projection, aggregate_relations
from archkeel.explorer.query.dispatch import query


def _layered_fixture(db: sqlite3.Connection, part: str, paths: tuple[str, str]) -> None:
    db.execute(
        "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'part','system','{}')",
        (f"part:{part}", part),
    )
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,layer,body) VALUES (?,?,"
        "'component',?,?,?,'{}')",
        [
            (f"component:{name}", name, f"part:{part}", part, layer)
            for name, layer in (("A", "Edge"), ("B", "Core"))
        ],
    )
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
        "VALUES (?,?,'module',?,?,?,'python','{}')",
        [
            (f"module:pkg.{mod}", f"pkg.{mod}", f"component:{name}", part, path)
            for mod, name, path in zip(("a", "b"), ("A", "B"), paths, strict=True)
        ],
    )


def test_projection_uses_temp_owner_index_without_automatic_index(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "ro.sqlite3"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _layered_fixture(db, "core", ("src/a.py", "src/b.py"))
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) "
            "VALUES (?,?,'function',?,'core','{}')",
            [
                ("definition:fa", "pkg.a.f", "module:pkg.a"),
                ("definition:fb", "pkg.b.f", "module:pkg.b"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES ('c1','definition:fa','definition:fb','call','core','resolved','{}')"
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


def test_projection_counter_examples_focus_hide_tests_discovery_and_empty(
    tmp_path: Path, native_schema: str
) -> None:
    empty = tmp_path / "empty.sqlite3"
    with sqlite3.connect(empty) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
    assert query(empty, tmp_path, "map", {"view": "components"})["edges"] == []

    disc_path = tmp_path / "discovery.sqlite3"
    with sqlite3.connect(disc_path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,is_test,body) "
            "VALUES (?,?,'module','system',?,'python',?,'{}')",
            [
                ("module:app", "app", "src/app.py", 0),
                ("module:test", "tests.test_app", "tests/test_app.py", 1),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp-test','module:test','module:app','import_site','local','{}')"
        )
    all_edges = query(disc_path, tmp_path, "map", {"view": "modules", "hide_tests": False})["edges"]
    hidden_edges = query(disc_path, tmp_path, "map", {"view": "modules", "hide_tests": True})[
        "edges"
    ]
    assert len(all_edges) == 1 and hidden_edges == []
    agg = query(disc_path, tmp_path, "relations", {"aggregate": all_edges[0]["aggregate_id"]})
    assert agg["total"] == 1

    focused_snap = tmp_path / "focus.sqlite3"
    with sqlite3.connect(focused_snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _layered_fixture(db, "main", ("src/app.py", "tests/test_app.py"))
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES ('e1','module:pkg.a','module:pkg.b','import','main','resolved','{}')"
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
