# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map retains actual ownership, layer and measured relationship boundaries."""

import json
import sqlite3
from pathlib import Path

import pytest

from archkeel.explorer_map import _projected
from archkeel.explorer_map_layout import _map_layout
from archkeel.explorer_queries import populate, query
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_verdict import VerdictRows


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
    from archkeel.explorer_layers import _layer_orders, _scope_order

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
        assert _scope_order(db, "part:main", _layer_orders(db)) == []


def test_target_conflicting_layer_orders_do_not_invent_rank(tmp_path: Path) -> None:
    from archkeel.explorer_queries import ContractRevision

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
        layout, _ = _map_layout(db, "module:m", "hierarchy", {})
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


def test_map_hierarchy_paging_and_unknown_calls(tmp_path: Path) -> None:
    for file in ("src/a/main.py", "src/a/sub/util.py", "src/b/other.py"):
        path = tmp_path / file
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("def f(): pass\n")
    component = lambda id, name, parent, layer: {  # noqa: E731
        "id": id,
        "name": name,
        "parent": parent,
        "layer": layer,
    }
    symbol = {
        "id": "function",
        "kind": "function",
        "module": "a.main",
        "qualified_name": "a.main.f",
        "evidence_ids": [],
    }
    call = {
        "id": "unknown-call",
        "source_definition_id": "function",
        "source_module": "a.main",
        "expression": "dynamic()",
        "targets": [],
        "status": "unresolved",
        "candidates_truncated": False,
        "evidence_ids": [],
    }
    target_symbol = {
        "id": "target",
        "kind": "function",
        "module": "b.other",
        "qualified_name": "b.other.g",
        "evidence_ids": [],
    }
    resolved = {
        "id": "call-site",
        "source_definition_id": "function",
        "source_module": "a.main",
        "target_definition_id": "target",
        "expression": "g()",
        "targets": ["b.other.g"],
        "status": "resolved",
        "candidates_truncated": False,
        "evidence_ids": [],
    }
    topology = {
        "version": 1,
        "components": [
            component("part", "Part", None, None),
            component("A", "A", "part", "business"),
            component("B", "B", "part", "business"),
        ],
        "modules": [
            {"name": "a.main", "path": "src/a/main.py", "component": "A"},
            {"name": "a.util", "path": "src/a/sub/util.py", "component": "A"},
            {"name": "b.other", "path": "src/b/other.py", "component": "B"},
        ],
        "edges": [
            {
                "id": "import",
                "source": "a.main",
                "target": "b.other",
                "resolution": "resolved",
                "count": 3,
            }
        ],
        "component_edges": [
            {
                "id": "component-import",
                "source": "A",
                "target": "B",
                "resolution": "resolved",
                "count": 1,
            }
        ],
        "requires": [{"source": "A", "target": "B"}],
        "explorer": [
            {
                "language": "python",
                "symbols": [symbol, target_symbol],
                "calls": [call, resolved, dict(resolved, id="second-call")],
            }
        ],
    }
    path = tmp_path / "cache" / "sample.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    root = query(path, tmp_path, "map", {"parent": "component:part", "view": "components"})
    assert root["total"] == 2
    assert len([g for g in root["groups"] if g["kind"] == "layer"]) == 1
    assert {e["kind"] for e in root["edges"]} == {"import", "requires", "call"}
    component_import = next(edge for edge in root["edges"] if edge["kind"] == "import")
    assert (component_import["source"], component_import["target"]) == (
        "component:A",
        "component:B",
    )
    contributors = query(
        path, tmp_path, "relations", {"aggregate": component_import["aggregate_id"]}
    )
    assert {row["id"] for row in contributors["items"]} == {
        "relation:component_import:component-import",
        "relation:module_import:import",
    }
    assert (contributors["total"], contributors["count"]) == (2, 3)
    assert {row["source_kind"]: row["count"] for row in contributors["origin_counts"]} == {
        "component": 1,
        "module": 3,
    }
    system_modules = query(path, tmp_path, "map", {"view": "modules"})
    assert system_modules["module_overview"] and system_modules["module_total"] == 3
    assert [(item["id"], item["module_count"]) for item in system_modules["items"]] == [
        ("component:part", 3)
    ]
    modules = query(path, tmp_path, "map", {"parent": "component:part", "view": "modules"})
    assert modules["total"] == 3
    assert any(g["kind"] == "directory" and g["path"] == "src/a/sub" for g in modules["groups"])
    main = next(item for item in modules["items"] if item["id"] == "module:a.main")
    assert (main["unresolved_calls"], main["recorded_calls"]) == (1, 3)
    for owner in (system_modules["items"][0]["id"], main["id"], root["groups"][0]["id"]):
        open_calls = query(
            path, tmp_path, "relations", {"scope": "unlinked_calls", "element": owner}
        )
        assert [site["expression"] for site in open_calls["items"]] == ["dynamic()"]
    assert root["groups"][0]["unresolved_calls"] == 1
    assert system_modules["items"][0]["recorded_calls"] == 3
    assert any(e["id"] == "relation:module_import:import" for e in modules["edges"])
    projected = next(
        e for e in modules["edges"] if e["kind"] == "call" and e["target"] == "module:b.other"
    )
    assert (projected["source"], projected["target"], projected["count"]) == (
        "module:a.main",
        "module:b.other",
        2,
    )
    assert projected["relation_id"] == "relation:call:call-site"
    contributors = {"aggregate": projected["aggregate_id"], "limit": 1}
    first_call = query(path, tmp_path, "relations", contributors)
    assert [row["id"] for row in first_call["items"]] == ["relation:call:call-site"]
    assert first_call["total"] == 2
    next_call = query(
        path, tmp_path, "relations", contributors | {"cursor": first_call["next_cursor"]}
    )
    assert [row["id"] for row in next_call["items"]] == ["relation:call:second-call"]
    assert next_call["next_cursor"] is None
    assert main["open_target"] == "map"
    assert (
        next(item for item in modules["items"] if item["id"] == "module:a.util")["open_target"]
        == "map"
    )
    symbol_map = query(path, tmp_path, "map", {"parent": "module:a.main", "view": "hierarchy"})
    assert [item["id"] for item in symbol_map["items"]] == ["definition:function"]
    assert (
        query(path, tmp_path, "evidence", {"relation": projected["relation_id"]})["relation"][
            "expression"
        ]
        == "g()"
    )
    page = query(path, tmp_path, "map", {"parent": "component:part", "view": "modules", "limit": 1})
    assert page["total"] == 3 and not page["scope_complete"] and page["next_cursor"]
    assert (
        query(
            path,
            tmp_path,
            "map",
            {"parent": "component:part", "view": "modules", "cursor": page["next_cursor"]},
        )["items"][0]["id"]
        == "module:a.util"
    )
    functions = query(path, tmp_path, "map", {"parent": "module:a.main", "view": "modules"})
    assert any(
        edge["target"] is None and edge["resolution"] == "unresolved" for edge in functions["edges"]
    )
    assert {stub["id"] for stub in functions["stubs"]} == {
        "definition:target",
        "module:b.other",
    }
    topology["modules"].extend(
        {"name": f"a.extra{index}", "path": "src/a/main.py", "component": "A"}
        for index in range(36)
    )
    topology["components"][2]["layer"] = "storage"
    dense_path = tmp_path / "cache" / "dense.sqlite"
    publish_snapshot(
        dense_path,
        SnapshotIdentity("rev", "contract", "dense"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    first = query(
        dense_path, tmp_path, "map", {"parent": "component:part", "view": "modules", "limit": 1}
    )
    assert first["module_overview"] and first["module_total"] == 39
    assert first["items"][0]["module_count"] == 38 and first["next_cursor"]
    second = query(
        dense_path,
        tmp_path,
        "map",
        {"parent": "component:part", "view": "modules", "limit": 1, "cursor": first["next_cursor"]},
    )
    assert second["items"][0]["id"] == "component:B"
    leaf = query(
        dense_path, tmp_path, "map", {"parent": "component:A", "view": "modules", "limit": 1}
    )
    assert not leaf["module_overview"] and leaf["module_total"] == 38
    assert leaf["items"][0]["kind"] == "module" and leaf["next_cursor"] is not None
    hierarchy = query(
        dense_path, tmp_path, "map", {"parent": "component:part", "view": "hierarchy"}
    )
    assert hierarchy["module_total"] == 39 and hierarchy["next_cursor"] is None
    business = next(item for item in hierarchy["items"] if item["name"] == "business")
    assert business["collapsed"] and business["module_count"] == 38
    storage = next(item for item in hierarchy["groups"] if item["name"] == "storage")
    focused = query(
        dense_path,
        tmp_path,
        "map",
        {"parent": "component:part", "view": "hierarchy", "focus": storage["id"]},
    )
    assert all(storage["id"] in (edge["source"], edge["target"]) for edge in focused["edges"])
    focus_import = next(edge for edge in focused["edges"] if edge["kind"] == "import")
    stored = query(dense_path, tmp_path, "relations", {"aggregate": focus_import["aggregate_id"]})
    assert {row["id"] for row in stored["items"]} == {
        "relation:component_import:component-import",
        "relation:module_import:import",
    }
    related = [
        edge
        for edge in hierarchy["edges"]
        if edge["source"] == business["id"] and edge["target"] == "component:B"
    ]
    declared = query(dense_path, tmp_path, "relations", {"element": "component:A"})["items"]
    requires = next(row["id"] for row in declared if row["kind"] == "requires")
    assert {(edge["kind"], edge["relation_id"]) for edge in related} == {
        ("call", "relation:call:call-site"),
        ("import", "relation:module_import:import"),
        ("requires", requires),
    }
    imported = next(edge for edge in related if edge["kind"] == "import")
    contributors = query(dense_path, tmp_path, "relations", {"aggregate": imported["aggregate_id"]})
    assert {(row["source"], row["target"]) for row in contributors["items"]} == {
        ("module:a.main", "module:b.other"),
        ("component:A", "component:B"),
    }
    drill = query(dense_path, tmp_path, "map", {"parent": business["id"], "view": "hierarchy"})
    assert drill["module_total"] == 38 and drill["next_cursor"] is None
    assert [item["id"] for item in drill["items"]] == ["component:A"]
    root_shape = query(path, tmp_path, "map", {"parent": "component:part", "view": "hierarchy"})
    assert {item["id"] for item in root_shape["items"]} == {"component:A", "component:B"}
    with pytest.raises(ValueError, match="unknown map parent"):
        query(path, tmp_path, "map", {"parent": "made-up"})


def test_large_flat_hierarchy_has_a_scoped_find_for_every_module(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "components": [{"id": "one", "name": "Owner", "parent": None}],
        "modules": [
            {"name": f"app.m{i:04d}", "path": "src/same.py", "component": "one"}
            for i in range(8200)
        ],
        "edges": [],
    }
    path = tmp_path / "cache" / "flat.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "flat"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    system = query(path, tmp_path, "map", {"view": "hierarchy"})
    assert system["module_total"] == 8200 and not system["scope_truncated"]
    assert [(item["id"], item["module_count"]) for item in system["items"]] == [
        ("component:one", 8200)
    ]
    leaf = query(path, tmp_path, "map", {"parent": "component:one", "view": "hierarchy"})
    assert not leaf["scope_truncated"] and leaf["next_cursor"] is None
    assert len(leaf["items"]) == 36
    assert all(item["kind"] == "file_group" for item in leaf["items"])
    assert sum(item["module_count"] for item in leaf["items"]) == 8200
    last = leaf["items"][-1]
    assert last["open_target"] == "map"
    nested = query(path, tmp_path, "map", {"parent": last["id"], "view": "hierarchy"})
    assert nested["items"][-1]["name"].endswith("m8199")
    assert nested["next_cursor"] is None
    from_group = query(path, tmp_path, "search", {"parent": last["id"], "text": "m8199"})
    assert [item["name"] for item in from_group["items"]] == ["app.m8199"]
    found = query(path, tmp_path, "search", {"parent": "component:one", "text": "m8199"})
    assert [item["name"] for item in found["items"]] == ["app.m8199"]


def test_system_modules_keeps_both_languages_before_leaf_paging(tmp_path: Path) -> None:
    parts = [("shell", "python", "py", 40), ("core", "rust", "rs", 2)]
    topology = {
        "version": 1,
        "edges": [],
        "components": [
            {"id": owner, "name": owner, "language": lang, "parent": None}
            for owner, lang, _, _ in parts
        ],
        "modules": [
            {
                "name": f"{lang}.module{index}",
                "component": owner,
                "language": lang,
                "path": f"{owner}/module{index}.{ext}",
            }
            for owner, lang, ext, count in parts
            for index in range(count)
        ],
    }
    path = tmp_path / "cache" / "mixed.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    result = query(path, tmp_path, "map", {"parent": "system", "view": "modules"})
    assert {item["id"]: item["module_count"] for item in result["items"]} == {
        "component:shell": 40,
        "component:core": 2,
    }
    assert result["next_cursor"] is None
    rust = query(path, tmp_path, "map", {"parent": "component:core", "view": "modules"})
    assert [item["name"] for item in rust["items"]] == ["rust.module0", "rust.module1"]


def test_large_branch_uses_existing_directories_before_file_groups(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "components": [{"id": "owner", "name": "Owner", "parent": None}],
        "edges": [],
        "modules": [
            {
                "name": f"app.part{directory:02}.file{index}",
                "path": f"src/part{directory:02}/file{index}.py",
                "component": "owner",
            }
            for directory in range(20)
            for index in range(2)
        ],
    }
    path = tmp_path / "cache" / "folders.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "folders"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    result = query(path, tmp_path, "map", {"parent": "component:owner", "view": "hierarchy"})
    assert result["module_total"] == 40
    assert len(result["items"]) == 36
    assert {item["kind"] for item in result["items"]} == {"directory", "module"}
    assert result["groups"]
    collapsed = next(item for item in result["items"] if item["kind"] == "directory")
    drill = query(path, tmp_path, "map", {"parent": collapsed["id"], "view": "hierarchy"})
    assert len(drill["items"]) == collapsed["module_count"] == 2


def test_layer_group_preserves_architectural_parent_and_decodes_relation_names(
    tmp_path: Path,
) -> None:
    topology = {
        "version": 1,
        "components": [
            {"id": "shop", "name": "Shop", "parent": None},
            {"id": "cli", "name": "CLI", "parent": "shop", "layer": "Edge"},
            {"id": "model", "name": "Model", "parent": "shop", "layer": "Core"},
        ],
        "modules": [
            {"name": "shop.my_x2d_cli", "path": "src/my-cli.ts", "component": "cli"},
            {"name": "shop.my_x2d_model", "path": "src/my-model.ts", "component": "model"},
        ],
        "edges": [
            {
                "id": "e1",
                "source": "shop.my_x2d_cli",
                "target": "shop.my_x2d_model",
                "resolution": "resolved",
            }
        ],
    }
    path = tmp_path / "layers.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    scene = query(path, tmp_path, "map", {"parent": "component:shop", "view": "components"})
    by_id = {item["id"]: item for item in scene["items"]}
    assert by_id["component:cli"]["parent"] == "component:shop"
    assert by_id["component:cli"]["layer_group"] == '["layer","component:shop","Edge"]'
    assert by_id["component:model"]["parent"] == "component:shop"
    assert by_id["component:model"]["layer_group"] == '["layer","component:shop","Core"]'
    rels = query(path, tmp_path, "relations", {"element": "module:shop.my_x2d_cli"})
    assert rels["items"][0]["source_name"] == "shop.my-cli"
    assert rels["items"][0]["target_name"] == "shop.my-model"


def test_unscanned_part_components_have_null_module_count(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "system_parts": [
            {"id": "scanned", "title": "Scanned"},
            {"id": "unscanned", "title": "Unscanned"},
        ],
        "components": [
            {"id": "used", "name": "Used", "part": "scanned", "parent": None},
            {"id": "empty", "name": "Empty", "part": "scanned", "parent": None},
            {"id": "skipped", "name": "Skipped", "part": "unscanned", "parent": None},
        ],
        "modules": [
            {
                "name": "scanned.mod",
                "path": "scanned/mod.py",
                "component": "used",
                "part": "scanned",
            }
        ],
        "edges": [],
    }
    path = tmp_path / "parts.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(
            db, topology, tmp_path, VerdictRows("PASS", 0, 0, 0, None, {}, (), (), {})
        ),
        "complete",
    )
    scanned_scene = query(path, tmp_path, "map", {"parent": "part:scanned"})
    scanned_counts = {item["id"]: item["module_count"] for item in scanned_scene["items"]}
    assert scanned_counts == {"component:used": 1, "component:empty": 0}
    unscanned_scene = query(path, tmp_path, "map", {"parent": "part:unscanned"})
    assert unscanned_scene["items"][0]["module_count"] is None
