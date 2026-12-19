# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify the union of complete map pages and their underlying evidence."""

import json
import shutil
import sqlite3
from contextlib import closing
from pathlib import Path

import pytest
from store_fixture import populate, publish_snapshot

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.map.nodes import StructuralKind
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import Row
from archkeel.explorer.snapshot.store import SnapshotIdentity


def _sample_symbols(path: Path, root: Path, filename: str) -> list[Row]:
    page = query(path, root, "search", {"text": "sample."})
    assert page["next_cursor"] is None
    modules = [row for row in page["items"] if row["kind"] == StructuralKind.MODULE]
    assert [(row["id"], row["path"]) for row in modules] == [("module:sample", filename)]
    return [row for row in page["items"] if row["kind"] != StructuralKind.MODULE]


def test_observed_facts_survive_snapshot_queries(tmp_path: Path) -> None:
    visibility = {"kind": "public", "basis": "declared", "spelling": ""}
    details = {
        "read": {
            "visibility_detail": visibility,
            "returns_shape": {"shape": "primitive", "text": "int", "name": "int"},
        },
        "Mode": {
            "visibility_detail": visibility,
            "class_kind": "enum",
            "enum_members": ["Ready"],
        },
    }
    route = {
        "reexport_chain": ["inner.Mode"],
        "route_complete": False,
        "published_as": "Mode",
        "binding": "Mode",
    }
    symbol = {"module": "sample", "evidence_ids": []}
    site = {
        "source_module": "sample",
        "target_module": "inner",
        "resolution": "external",
        "evidence_ids": [],
    }
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "sample", "component": None, "path": "sample.py"}],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    dict(
                        symbol,
                        id="enum",
                        qualified_name="sample.Mode",
                        kind="class",
                        **details["Mode"],
                    ),
                    dict(
                        symbol,
                        id="fn",
                        qualified_name="sample.read",
                        kind="function",
                        **details["read"],
                    ),
                    dict(symbol, id="old", qualified_name="sample.old", kind="function"),
                ],
                "imports": [
                    dict(site, id="observed", **route),
                    dict(site, id="old"),
                ],
            }
        ],
    }
    path = tmp_path / "observed.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    fields = details["Mode"].keys() | details["read"].keys()
    parent = {"parent": "module:sample"}
    for items in (
        _sample_symbols(path, tmp_path, "sample.py"),
        query(path, tmp_path, "children", parent)["items"],
        query(path, tmp_path, "map", parent | {"view": "hierarchy"})["items"],
    ):
        assert len(items) == len(details) + 1
        assert {
            row["display_name"]: {key: row[key] for key in fields if key in row} for row in items
        } == details | {"old": {}}
    relations = query(
        path, tmp_path, "relations", {"element": "module:sample", "kind": "import_site"}
    )
    assert {
        row["fact_id"]: {key: row[key] for key in route if key in row} for row in relations["items"]
    } == {"observed": route, "old": {}}


def test_a_non_public_item_is_never_published_as_public(tmp_path: Path) -> None:
    """The public surface is selected from `visibility_detail`, so no stage may widen it."""
    kinds = {"shown": "public", "crate_only": "package", "hidden": "private"}
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "sample", "component": None, "path": "sample.rs"}],
        "edges": [],
        "explorer": [
            {
                "language": "rust",
                "symbols": [
                    {
                        "id": name,
                        "module": "sample",
                        "evidence_ids": [],
                        "qualified_name": f"sample.{name}",
                        "kind": "function",
                        "visibility_detail": {"kind": kind, "basis": "declared", "spelling": kind},
                    }
                    for name, kind in kinds.items()
                ],
            }
        ],
    }
    path = tmp_path / "visibility.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    for items in (
        query(path, tmp_path, "children", {"parent": "module:sample"})["items"],
        _sample_symbols(path, tmp_path, "sample.rs"),
    ):
        assert len(items) == len(kinds)
        assert {row["display_name"]: row["visibility_detail"]["kind"] for row in items} == kinds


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
        "components": [
            {"id": owner, "name": owner, "parent": None, "part": part}
            for owner, part in (("A", "first"), ("B", "second"))
        ],
        "modules": [
            {
                "name": name,
                "component": owner,
                "path": name + ".rs",
                "part": "first",
                "language": "rust",
            }
            for name, owner in (("inside", "A"), ("outside", "B"))
        ],
        "edges": [],
        "explorer": [{"part": "first", "language": "rust", "symbols": definitions, "calls": calls}],
    }
    path = tmp_path / "scope.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    args = {"parent": 'module@["first","inside"]', "view": "hierarchy"}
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
        f'definition@["first","{row["id"]}"]' for row in definitions if row["module"] == "inside"
    }
    assert set(paged["stubs"]) == {
        f'definition@["first","{row["id"]}"]' for row in definitions if row["module"] == "outside"
    }
    assert all(row["language"] == "rust" for row in paged["items"].values())
    facts = {edge["fact_id"]: edge for edge in paged["edges"].values()}
    assert set(facts) == {row["id"] for row in calls}
    external = paged["stubs"]['definition@["first","external"]']
    assert external["stub"] and external["parent"] == 'module@["first","outside"]'
    assert [row["id"] for row in external["context"]] == [
        "part:second",
        "component:B",
        'module@["first","outside"]',
    ]
    for relation, endpoint in (("out", "target"), ("in", "source")):
        assert facts[relation][endpoint] == external["id"]
    assert facts["open"]["target"] is None
    assert facts["open"]["origin"] == "observed_static"
    assert facts["open"]["scope_class"] == "untargeted"
    assert facts["out"]["scope_class"] == "boundary"
    assert page["scope_counts"]["untargeted"] == {"drawn": 0, "underlying": 1, "not_drawn": 1}
    assert page["scope_counts"]["boundary"] == {"drawn": 207, "underlying": 207, "not_drawn": 0}
    with pytest.raises(ValueError, match="invalid map cursor"):
        query(path, tmp_path, "map", args | {"cursor": cursor, "parent": "part:first"})

    part = query(path, tmp_path, "map", {"parent": "part:first", "view": "hierarchy"})
    assert [row["id"] for row in part["items"]] == ["component:A"]
    outbound = next(edge for edge in part["edges"] if edge["target"] == external["id"])
    listed = query(path, tmp_path, "relations", {"aggregate": outbound["aggregate_id"]})
    assert listed["count"] == 1 and listed["items"][0]["fact_id"] == "out"


def test_overlapping_imports_keep_separate_counts_and_evidence(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "components": [{"id": name, "name": name, "parent": None} for name in ("A", "B")],
        "modules": [
            {"name": "a", "path": "a.rs", "component": "A", "part": "core"},
            {"name": "b", "path": "b.rs", "component": "B", "part": "core"},
        ],
        "edges": [
            {"id": "model", "source": "a", "target": "b", "resolution": "resolved", "part": "core"}
        ],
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
    extended = tmp_path / "extended.sqlite"

    publish_snapshot(path, identity, lambda db: populate(db, topology, tmp_path), "UNKNOWN")
    shutil.copyfile(path, extended)
    with closing(sqlite3.connect(extended)) as db:
        db.execute("CREATE TABLE unrelated_extension(body TEXT)")

    published_pages = []
    for snapshot in (path, extended):
        cursor = ""
        pages = []
        while True:
            page = query(snapshot, tmp_path, "map", {"limit": 1, "cursor": cursor})
            cursor = page.pop("next_cursor")
            page.pop("snapshot")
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


def test_part_layers_follow_declared_order_and_open_direct_components(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "layers.sqlite"
    with sqlite3.connect(path) as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO snapshot_meta"
            "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
            "VALUES (?,'base','verification','tree','contract',?,1)",
            (CURRENT_STORE_FORMAT, str(tmp_path.resolve())),
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,layer,body) VALUES (?,?,?,?,?,?,'{}')",
            [
                ("part:core", "Core", "part", "system", "core", None),
                ("component:A", "A", "component", "part:core", "core", "model"),
                ("component:B", "B", "component", "part:core", "core", "eval"),
            ],
        )
        db.execute(
            "INSERT INTO declared_layers(seq,part,layers_json) VALUES (0,'core',?)",
            (json.dumps(["foundation", "model", "eval"]),),
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('requires','component:A','component:B','requires','declared','{}')"
        )
    layers = query(path, tmp_path, "map", {"parent": "part:core", "view": "hierarchy"})["items"]
    assert [(item["kind"], item["name"], item["layer_rank"]) for item in layers] == [
        ("layer", "foundation", 0),
        ("layer", "model", 1),
        ("layer", "eval", 2),
    ]
    components = query(path, tmp_path, "map", {"parent": layers[1]["id"], "view": "hierarchy"})
    assert [
        (item["id"], item["layer_rank"], item["parent"], item["layer_group"])
        for item in components["items"]
    ] == [
        ("component:A", 1, "part:core", layers[1]["id"]),
    ]
    [stub] = components["stubs"]
    assert stub["parent"] == "part:core"
    assert stub["layer_group"] == layers[2]["id"]
    assert [item["id"] for item in stub["context"]] == ["part:core", layers[2]["id"]]
