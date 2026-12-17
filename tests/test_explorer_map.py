# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map retains actual ownership, layer and measured relationship boundaries."""

import json
import sqlite3
from pathlib import Path

from archkeel.explorer.map.layout import map_layout
from archkeel.explorer.map.views import _projected
from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.finding import VerdictRows


def test_verified_part_layer_order_keeps_declared_rank(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "components": [
            {"id": "shop", "name": "Shop", "parent": None},
            {"id": "cli", "name": "CLI", "parent": "shop", "layer": "Edge"},
            {"id": "model", "name": "Model", "parent": "shop", "layer": "Core"},
            {"id": "other", "name": "Other", "parent": None},
            {"id": "other-cli", "name": "Other CLI", "parent": "other", "layer": "Edge"},
        ],
        "modules": [],
        "edges": [],
    }

    def build(db) -> None:
        populate(db, topology, tmp_path, VerdictRows("PASS", 0, 0, 0, None, {}, (), (), {}))
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute(
            "INSERT INTO frame VALUES (?)",
            (
                json.dumps(
                    {
                        "topology": {
                            "layers": [
                                {"part": "shop", "layers": ["Edge", "Adapters", "Core"]},
                                {"part": "other", "layers": ["Core", "Edge"]},
                            ]
                        }
                    }
                ),
            ),
        )

    path = tmp_path / "verified.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "policy", "source"), build, "complete")
    scene = query(path, tmp_path, "map", {"parent": "component:shop"})
    assert {group["name"]: group["layer_rank"] for group in scene["groups"]} == {
        "Edge": 0,
        "Core": 2,
    }
    other = query(path, tmp_path, "map", {"parent": "component:other"})
    assert other["groups"][0]["layer_rank"] == 1


def test_verified_conflicting_layer_orders_do_not_invent_rank(tmp_path: Path) -> None:
    """A Verification follows the same conflict rule as a Target: no rank from two orders."""
    topology = {
        "version": 1,
        "system_parts": [{"id": "main", "title": "main"}],
        "components": [
            {"id": "cli", "name": "CLI", "part": "main", "parent": None, "layer": "Edge"},
            {"id": "model", "name": "Model", "part": "main", "parent": None, "layer": "Core"},
        ],
        "modules": [],
        "edges": [],
    }

    def build(db) -> None:
        populate(db, topology, tmp_path, VerdictRows("PASS", 0, 0, 0, None, {}, (), (), {}))
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        layers = [
            {"part": "main", "layers": ["Edge", "Core"]},
            {"part": "main", "layers": ["Core", "Edge"]},
        ]
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"topology": {"layers": layers}}),))

    path = tmp_path / "conflict.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "policy", "source"), build, "complete")
    scene = query(path, tmp_path, "map", {"parent": "part:main", "view": "components"})
    assert {group["name"] for group in scene["groups"]} == {"Edge", "Core"}
    assert all("layer_rank" not in item for item in [*scene["groups"], *scene["items"]])


def test_conflicting_part_order_does_not_inherit_system_rank() -> None:
    from archkeel.explorer.map.layers import layer_orders, scope_order

    with sqlite3.connect(":memory:") as db:
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("CREATE TABLE element(id TEXT, parent TEXT)")
        db.execute("INSERT INTO element VALUES ('part:main', 'system')")
        layers = [
            {"layers": ["Edge", "Core"]},
            {"part": "main", "layers": ["Edge", "Core"]},
            {"part": "main", "layers": ["Core", "Edge"]},
        ]
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"topology": {"layers": layers}}),))
        assert scope_order(db, "part:main", layer_orders(db)) == []


def test_target_conflicting_layer_orders_do_not_invent_rank(tmp_path: Path) -> None:
    from archkeel.explorer.records.rows import ContractRevision

    topology = {
        "version": 1,
        "components": [
            {"id": "shop", "name": "Shop", "parent": None},
            {"id": "cli", "name": "CLI", "parent": "shop", "layer": "Edge"},
        ],
        "modules": [],
        "edges": [],
    }
    path = tmp_path / "target.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(
            db,
            topology,
            tmp_path,
            contract_revision=ContractRevision("digest", {}),
            target_layers=(
                {"rule": "first", "layers": ["Edge", "Core"]},
                {"rule": "second", "layers": ["Core", "Edge"]},
            ),
        ),
        "not collected",
    )
    scene = query(path, tmp_path, "map", {"parent": "component:shop"})
    assert "layer_rank" not in scene["groups"][0]
    assert "layer_rank" not in scene["items"][0]


def test_system_parts_keep_empty_and_unknown_component_ownership(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "system_parts": [{"id": "core", "title": "Core"}, {"id": "empty", "title": "Empty"}],
        "components": [
            {"id": "collector", "name": "Python collector", "parent": None},
            {"id": "unknown", "name": "Unknown", "parent": None},
            {"id": "mixed", "name": "Mixed", "parent": None},
            {"id": "planned", "name": "Planned", "parent": None, "part": "empty"},
        ],
        "modules": [
            {
                "name": "collector",
                "path": "collector.rs",
                "component": "collector",
                "part": "core",
                "language": "rust",
            },
            {
                "name": "mixed.a",
                "path": "a.rs",
                "component": "mixed",
                "part": "core",
                "language": "rust",
            },
            {
                "name": "mixed.b",
                "path": "b.py",
                "component": "mixed",
                "part": "other",
                "language": "python",
            },
        ],
        "edges": [],
        "interfaces": [{"id": "bridge", "source": "core", "target": "empty"}],
    }
    path = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    root = query(path, tmp_path, "map", {"parent": "system", "view": "components"})
    assert {item["id"] for item in root["items"]} == {
        "part:core",
        "part:empty",
        "component:unknown",
        "component:mixed",
    }
    assert next(item for item in root["items"] if item["id"] == "part:empty")["language_unknown"]
    mixed = next(item for item in root["items"] if item["id"] == "component:mixed")
    assert mixed["part_ownership"] == "unknown"
    assert mixed["languages"] == ["python", "rust"] and mixed["language"] is None
    part = query(path, tmp_path, "map", {"parent": "part:core", "view": "hierarchy"})
    assert [(item["name"], item["language"]) for item in part["items"]] == [
        ("Python collector", "rust")
    ]
    empty = query(path, tmp_path, "map", {"parent": "part:empty", "view": "hierarchy"})
    assert [item["id"] for item in empty["items"]] == ["component:planned"]
    interface = next(edge for edge in root["edges"] if edge["kind"] == "interface")
    assert (interface["source"], interface["target"]) == ("part:core", "part:empty")
    with sqlite3.connect(path) as db:
        assert (
            db.execute(
                "SELECT relation.id FROM relation "
                "LEFT JOIN element source ON source.id=relation.source "
                "LEFT JOIN element target ON target.id=relation.target "
                "WHERE source.id IS NULL OR (target.id IS NULL "
                "AND coalesce(relation.target NOT LIKE 'open_module:%', relation.kind!='call'))"
            ).fetchall()
            == []
        )


def test_module_map_includes_all_recorded_symbol_kinds_across_pages() -> None:
    with sqlite3.connect(":memory:") as db:
        db.execute(
            "CREATE TABLE element(id TEXT PRIMARY KEY, name TEXT, kind TEXT, "
            "parent TEXT, body TEXT)"
        )
        db.execute(
            "INSERT INTO element VALUES (?, ?, ?, ?, ?)",
            ("module:m", "m", "module", "component:c", "{}"),
        )
        for kind in ("alias", "constant", "function", "macro", "type_alias"):
            body = {"id": kind, "name": kind, "kind": kind, "parent": "module:m"}
            db.execute(
                "INSERT INTO element VALUES (?, ?, ?, ?, ?)",
                (kind, kind, kind, "module:m", json.dumps(body)),
            )
        layout, _ = map_layout(db, "module:m", "hierarchy", {})
        found = [item["kind"] for item in layout["items"]]
        assert found == ["alias", "constant", "function", "macro", "type_alias"]


def test_static_imports_keep_both_origins_for_the_same_pair() -> None:
    db = sqlite3.connect(":memory:")
    db.executescript(
        "CREATE TABLE element(id TEXT PRIMARY KEY, parent TEXT, kind TEXT, body TEXT);"
        "CREATE TABLE relation(id TEXT PRIMARY KEY, source TEXT, target TEXT, "
        "kind TEXT, body TEXT);"
    )
    db.executemany(
        "INSERT INTO element VALUES (?,?,?,?)",
        [
            ("component:A", None, "component", "{}"),
            ("component:B", None, "component", "{}"),
            ("module:a", "component:A", "module", '{"component":"component:A"}'),
            ("module:b", "component:B", "module", '{"component":"component:B"}'),
            ("module:c", "component:B", "module", '{"component":"component:B"}'),
        ],
    )
    db.executemany(
        "INSERT INTO relation VALUES (?,?,?,?,?)",
        [
            ("static-a-b", "module:a", "module:b", "import_site", '{"resolution":"local"}'),
            ("static-a-c", "module:a", "module:c", "import_site", '{"resolution":"local"}'),
            ("unresolved", "module:a", "module:c", "import_site", '{"resolution":"unresolved"}'),
            ("model-a-b", "module:a", "module:b", "import", '{"resolution":"resolved"}'),
        ],
    )
    edges = _projected(db, "system", "components", ["component:A", "component:B"], [])
    assert len(edges) == 2
    assert {(row["kind"], row["count"]) for row in edges} == {("import", 1), ("import_site", 2)}


def test_aggregated_external_import_retains_its_name() -> None:
    with sqlite3.connect(":memory:") as db:
        db.executescript(
            "CREATE TABLE element(id TEXT PRIMARY KEY, parent TEXT, kind TEXT, body TEXT);"
            "CREATE TABLE relation(id TEXT PRIMARY KEY, source TEXT, target TEXT, "
            "kind TEXT, body TEXT);"
        )
        db.execute("INSERT INTO element VALUES ('part:main', 'system', 'part', '{}')")
        db.executemany(
            "INSERT INTO relation VALUES (?, 'part:main', 'open_module:json', 'import', ?)",
            [
                (str(index), json.dumps({"resolution": "builtin", "target_name": "json"}))
                for index in range(2)
            ],
        )
        [edge] = _projected(db, "system", "components", ["part:main"], [])
        assert edge["aggregate"] and edge["count"] == 2
        assert edge["target_name"] == "json"


def test_static_import_aggregate_pages_all_sites_and_evidence(tmp_path: Path) -> None:
    (tmp_path / "a.rs").write_text("use b;\n")
    (tmp_path / "b.rs").write_text("")
    imports = [
        {
            "id": f"I{i:03}",
            "source_module": "a",
            "target_module": "b",
            "resolution": "local",
            "evidence_class": "FACT",
            "evidence_ids": [f"E{i:03}"],
        }
        for i in range(205)
    ]
    topology = {
        "version": 1,
        "complete": False,
        "verdict": "UNKNOWN",
        "components": [
            {"id": "A", "name": "A", "parent": None},
            {"id": "B", "name": "B", "parent": None},
        ],
        "modules": [
            {"name": "a", "path": "a.rs", "component": "A"},
            {"name": "b", "path": "b.rs", "component": "B"},
        ],
        "edges": [
            {
                "id": "MODEL",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "count": 1,
                "facts": [{"id": "SITE-1"}],
                "evidence": [{"evidence_id": "MODEL-E", "path": "a.rs", "line": 1}],
            }
        ],
        "explorer": [{"language": "rust", "imports": imports}],
        "locations": {f"E{i:03}": {"path": "a.rs", "line": 1} for i in range(205)},
    }
    path = tmp_path / "static.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    result = query(path, tmp_path, "map", {"view": "components"})
    edge = next(row for row in result["edges"] if row["kind"] == "import_site")
    assert edge["count"] == 205
    model = next(row for row in result["edges"] if row["kind"] == "import")
    assert model["count"] == 1
    model_items = query(path, tmp_path, "relations", {"aggregate": model["aggregate_id"]})["items"]
    assert model_items[0]["facts"] == [{"id": "SITE-1"}]
    assert model_items[0]["evidence"][0]["evidence_id"] == "MODEL-E"
    first = query(path, tmp_path, "relations", {"aggregate": edge["aggregate_id"], "limit": 200})
    last = query(
        path,
        tmp_path,
        "relations",
        {"aggregate": edge["aggregate_id"], "cursor": first["next_cursor"], "limit": 200},
    )
    sites = first["items"] + last["items"]
    assert len(sites) == 205
    assert {site["fact_id"] for site in sites} == {item["id"] for item in imports}
    assert {site["evidence_ids"][0] for site in sites} == {f"E{i:03}" for i in range(205)}
    assert {(site["evidence"][0]["path"], site["evidence"][0]["line"]) for site in sites} == {
        ("a.rs", 1)
    }
    assert last["next_cursor"] is None
    assert first["origin_counts"] == [
        {"part": None, "kind": "import_site", "source_kind": "module", "total": 205, "count": 205}
    ]
