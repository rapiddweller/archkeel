# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map retains actual ownership, layer and measured relationship boundaries."""

import json
import sqlite3
from pathlib import Path

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.map.layout import map_layout
from archkeel.explorer.map.views import _projected
from archkeel.explorer.query.dispatch import query


def _layers(db, declarations):
    db.executemany(
        "INSERT INTO declared_layers(seq,part,layers_json,body_json) VALUES (?,?,?,?)",
        [
            (seq, part, json.dumps(layers), json.dumps({"part": part, "layers": layers}))
            for seq, (part, layers) in enumerate(declarations)
        ],
    )


def _components(db, items):
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,layer,body) VALUES (?,?,?,?,?,'{}')", items
    )


def _snapshot(db, schema, root, kind="verification"):
    db.executescript(schema)
    db.execute(
        "INSERT INTO snapshot_meta"
        "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
        "VALUES (?,'base',?,'source','policy',?,1)",
        (CURRENT_STORE_FORMAT, kind, str(root.resolve())),
    )


def test_verified_part_layer_order_keeps_declared_rank(tmp_path: Path, native_schema: str) -> None:
    path = tmp_path / "verified.sqlite"
    with sqlite3.connect(path) as db:
        _snapshot(db, native_schema, tmp_path)
        _components(
            db,
            [
                ("component:shop", "Shop", "component", "system", None),
                ("component:cli", "CLI", "component", "component:shop", "Edge"),
                ("component:model", "Model", "component", "component:shop", "Core"),
                ("component:other", "Other", "component", "system", None),
                ("component:other-cli", "Other CLI", "component", "component:other", "Edge"),
            ],
        )
        _layers(db, [("shop", ["Edge", "Adapters", "Core"]), ("other", ["Core", "Edge"])])
    scene = query(path, tmp_path, "map", {"parent": "component:shop"})
    assert {group["name"]: group["layer_rank"] for group in scene["groups"]} == {
        "Edge": 0,
        "Core": 2,
    }
    other = query(path, tmp_path, "map", {"parent": "component:other"})
    assert other["groups"][0]["layer_rank"] == 1


def test_verified_conflicting_layer_orders_do_not_invent_rank(
    tmp_path: Path, native_schema: str
) -> None:
    """A Verification follows the same conflict rule as a Target: no rank from two orders."""
    path = tmp_path / "conflict.sqlite"
    with sqlite3.connect(path) as db:
        _snapshot(db, native_schema, tmp_path)
        _components(
            db,
            [
                ("part:main", "main", "part", "system", None),
                ("component:cli", "CLI", "component", "part:main", "Edge"),
                ("component:model", "Model", "component", "part:main", "Core"),
            ],
        )
        _layers(db, [("main", ["Edge", "Core"]), ("main", ["Core", "Edge"])])
    scene = query(path, tmp_path, "map", {"parent": "part:main", "view": "components"})
    assert {group["name"] for group in scene["groups"]} == {"Edge", "Core"}
    assert all("layer_rank" not in item for item in [*scene["groups"], *scene["items"]])


def test_conflicting_part_order_does_not_inherit_system_rank(native_schema: str) -> None:
    from archkeel.explorer.map.layers import layer_orders, scope_order

    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        _components(db, [("part:main", "main", "part", "system", None)])
        _layers(
            db, [(None, ["Edge", "Core"]), ("main", ["Edge", "Core"]), ("main", ["Core", "Edge"])]
        )
        assert scope_order(db, "part:main", layer_orders(db)) == []


def test_target_conflicting_layer_orders_do_not_invent_rank(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "target.sqlite"
    with sqlite3.connect(path) as db:
        _snapshot(db, native_schema, tmp_path, "target")
        _components(
            db,
            [
                ("component:shop", "Shop", "component", "system", None),
                ("component:cli", "CLI", "component", "component:shop", "Edge"),
            ],
        )
        _layers(db, [(None, ["Edge", "Core"]), (None, ["Core", "Edge"])])
    scene = query(path, tmp_path, "map", {"parent": "component:shop"})
    assert "layer_rank" not in scene["groups"][0]
    assert "layer_rank" not in scene["items"][0]


def test_system_parts_keep_empty_and_unknown_component_ownership(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _snapshot(db, native_schema, tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,language,body) VALUES (?,?,?,?,?,?)",
            [
                ("part:core", "Core", "part", "system", "rust", '{"languages":["rust"]}'),
                ("part:empty", "Empty", "part", "system", None, '{"language_unknown":true}'),
                (
                    "component:collector",
                    "Python collector",
                    "component",
                    "part:core",
                    "rust",
                    '{"part_ownership":"assigned","languages":["rust"]}',
                ),
                (
                    "component:unknown",
                    "Unknown",
                    "component",
                    "system",
                    None,
                    '{"part_ownership":"unknown"}',
                ),
                (
                    "component:mixed",
                    "Mixed",
                    "component",
                    "system",
                    None,
                    '{"part_ownership":"unknown","languages":["python","rust"],"language":null}',
                ),
                (
                    "component:planned",
                    "Planned",
                    "component",
                    "part:empty",
                    None,
                    '{"part_ownership":"assigned"}',
                ),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('bridge','part:core','part:empty','interface','declared','{}')"
        )
        db.execute(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,relation_id,aggregate_id) "
            "VALUES (0,'part:core','part:empty','interface','declared',1,0,'bridge','')"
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


def test_module_map_includes_all_recorded_symbol_kinds_across_pages(native_schema: str) -> None:
    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        _components(db, [("module:m", "m", "module", "component:c", None)])
        kinds = ["alias", "constant", "function", "macro", "type_alias"]
        _components(db, [(kind, kind, kind, "module:m", None) for kind in kinds])
        layout, _ = map_layout(db, "module:m", "hierarchy", {})
        found = [item["kind"] for item in layout["items"]]
        assert found == kinds


def test_static_imports_keep_both_origins_for_the_same_pair(native_schema: str) -> None:
    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        _components(
            db,
            [
                ("component:A", "A", "component", "system", None),
                ("component:B", "B", "component", "system", None),
                ("module:a", "a", "module", "component:A", None),
                ("module:b", "b", "module", "component:B", None),
                ("module:c", "c", "module", "component:B", None),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) VALUES (?,?,?,?,?,'{}')",
            [
                ("static-a-b", "module:a", "module:b", "import_site", "local"),
                ("static-a-c", "module:a", "module:c", "import_site", "local"),
                ("unresolved", "module:a", "module:c", "import_site", "unresolved"),
                ("model-a-b", "module:a", "module:b", "import", "resolved"),
            ],
        )
        edges = _projected(db, "system", "components", ["component:A", "component:B"], [])
        assert len(edges) == 2
        assert {(row["kind"], row["count"]) for row in edges} == {("import", 1), ("import_site", 2)}


def test_aggregated_external_import_retains_its_name(native_schema: str) -> None:
    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        _components(db, [("part:main", "main", "part", "system", None)])
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,target_name,body) "
            "VALUES (?, 'part:main','open_module:json','import','builtin','json','{}')",
            [(str(index),) for index in range(2)],
        )
        [edge] = _projected(db, "system", "components", ["part:main"], [])
        assert edge["aggregate"] and edge["count"] == 2
        assert edge["target_name"] == "json"


def test_static_import_aggregate_pages_all_sites_and_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    (tmp_path / "a.rs").write_text("use b;\n")
    (tmp_path / "b.rs").write_text("")
    sites = [(f"I{i:03}", f"E{i:03}", i + 2) for i in range(205)]
    path = tmp_path / "static.sqlite"
    with sqlite3.connect(path) as db:
        _snapshot(db, native_schema, tmp_path)
        _components(
            db,
            [
                ("component:A", "A", "component", "system", None),
                ("component:B", "B", "component", "system", None),
                ("module:a", "a", "module", "component:A", None),
                ("module:b", "b", "module", "component:B", None),
            ],
        )
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'a.rs')")
        db.execute("INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,'MODEL-E',1,1)")
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,1)",
            [(loc, ref) for _, ref, loc in sites],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,loc_id,evidence_count,body) "
            "VALUES ('MODEL','module:a','module:b','import','resolved',1,1,?)",
            ('{"facts":[{"id":"SITE-1"}]}',),
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
            "VALUES ('MODEL',0,1,'MODEL-E')"
        )
        db.executemany(
            "INSERT INTO relation"
            "(id,source,target,kind,resolution,fact_id,loc_id,evidence_count,body) "
            "VALUES (?,'module:a','module:b','import_site','local',?,?,1,?)",
            [(key, key, loc, '{"evidence_class":"FACT"}') for key, _, loc in sites],
        )
        db.executemany(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) VALUES (?,0,?,?)",
            [(key, loc, ref) for key, ref, loc in sites],
        )
        db.executemany(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,relation_id,aggregate_id) "
            "VALUES (?,'component:A','component:B',?,?,?,1,?,?)",
            [
                (
                    seq,
                    kind,
                    resolution,
                    count,
                    ref,
                    json.dumps(
                        [
                            "system",
                            "components",
                            "",
                            "component:A",
                            "component:B",
                            kind,
                            resolution,
                            False,
                        ]
                    ),
                )
                for seq, (kind, resolution, count, ref) in enumerate(
                    [("import", "resolved", 1, "MODEL"), ("import_site", "local", 205, "I000")]
                )
            ],
        )
    fact_ids = {key for key, _, _ in sites}
    evidence_ids = {ref for _, ref, _ in sites}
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
    assert {site["fact_id"] for site in sites} == fact_ids
    assert {site["evidence_ids"][0] for site in sites} == evidence_ids
    assert {(site["evidence"][0]["path"], site["evidence"][0]["line"]) for site in sites} == {
        ("a.rs", 1)
    }
    assert last["next_cursor"] is None
    assert first["origin_counts"] == [
        {"part": None, "kind": "import_site", "source_kind": "module", "total": 205, "count": 205}
    ]
