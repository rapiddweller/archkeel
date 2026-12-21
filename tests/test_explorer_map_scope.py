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
from studio_dataset import _new_studio_store
from test_explorer_map_browser import published_import_fixture

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.map.nodes import StructuralKind
from archkeel.explorer.map.views import MapScopePages
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import Row


def _sample_symbols(path: Path, root: Path, filename: str) -> list[Row]:
    page = query(path, root, "search", {"text": "sample."})
    assert page["next_cursor"] is None
    modules = [row for row in page["items"] if row["kind"] == StructuralKind.MODULE]
    assert [(row["id"], row["path"]) for row in modules] == [("module:sample", filename)]
    return [row for row in page["items"] if row["kind"] != StructuralKind.MODULE]


def _sample_module(db: sqlite3.Connection, path: str, language: str) -> None:
    db.execute(
        "INSERT INTO element(id,name,kind,parent,path,language,body) "
        "VALUES ('module:sample','sample','module','system',?,?,'{}')",
        (path, language),
    )


def _sample_declaration(db: sqlite3.Connection, name: str, kind: str, details: Row) -> None:
    db.execute(
        "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,'module:sample',?)",
        (
            f"definition:{name}",
            f"sample.{name}",
            kind,
            json.dumps({"module": "sample", "display_name": name, **details}),
        ),
    )


def test_observed_facts_survive_snapshot_queries(tmp_path: Path, native_schema: str) -> None:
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
    path = tmp_path / "observed.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _sample_module(db, "sample.py", "python")
        _sample_declaration(db, "Mode", "class", details["Mode"])
        _sample_declaration(db, "read", "function", details["read"])
        _sample_declaration(db, "old", "function", {})
        db.executemany(
            "INSERT INTO relation(id,source,kind,resolution,fact_id,target_name,body) "
            "VALUES (?,'module:sample','import_site','external',?,'inner',?)",
            [(key, key, json.dumps(body)) for key, body in (("observed", route), ("old", {}))],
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


def test_a_non_public_item_is_never_published_as_public(tmp_path: Path, native_schema: str) -> None:
    """The public surface is selected from `visibility_detail`, so no stage may widen it."""
    kinds = {"shown": "public", "crate_only": "package", "hidden": "private"}
    path = tmp_path / "visibility.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _sample_module(db, "sample.rs", "rust")
        for name, kind in kinds.items():
            _sample_declaration(
                db,
                name,
                "function",
                {"visibility_detail": {"kind": kind, "basis": "declared", "spelling": kind}},
            )
    for items in (
        query(path, tmp_path, "children", {"parent": "module:sample"})["items"],
        _sample_symbols(path, tmp_path, "sample.rs"),
    ):
        assert len(items) == len(kinds)
        assert {row["display_name"]: row["visibility_detail"]["kind"] for row in items} == kinds


def test_scope_pages_keep_every_node_and_relation(tmp_path: Path, native_schema: str) -> None:
    inside = [f"f{i:03}" for i in range(220)]
    outside = ["external", *(f"extra{i:03}" for i in range(205))]
    calls: list[tuple[str, str, str | None]] = [
        (f"site{i:03}", inside[i // 220], inside[i % 220]) for i in range(601)
    ]
    calls += [("out", "f000", "external"), ("in", "external", "f000"), ("open", "f000", None)]
    calls += [(f"zzboundary{i:03}", "f000", f"extra{i:03}") for i in range(205)]
    path = tmp_path / "scope.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'part','system','{}')",
            [("part:first", "First"), ("part:second", "Second")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,'component',?,?,'{}')",
            [
                ("component:A", "A", "part:first", "first"),
                ("component:B", "B", "part:second", "second"),
            ],
        )
        for module, owner, names in (("inside", "A", inside), ("outside", "B", outside)):
            module_id = f'module@["first","{module}"]'
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
                "VALUES (?,?,'module',?,'first',?,'rust','{}')",
                (module_id, module, f"component:{owner}", f"{module}.rs"),
            )
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,part,language,body) "
                "VALUES (?,?,'function',?,'first','rust','{}')",
                [
                    (f'definition@["first","{name}"]', f"{module}.{name}", module_id)
                    for name in names
                ],
            )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,body) "
            "VALUES (?,?,?,'call','first',?,?,'{}')",
            [
                (
                    f"relation:{site}",
                    f'definition@["first","{source}"]',
                    f'definition@["first","{target}"]' if target is not None else None,
                    "resolved" if target is not None else "unresolved",
                    site,
                )
                for site, source, target in calls
            ],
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
    assert set(paged["items"]) == {f'definition@["first","{name}"]' for name in inside}
    assert set(paged["stubs"]) == {f'definition@["first","{name}"]' for name in outside}
    assert all(row["language"] == "rust" for row in paged["items"].values())
    facts = {edge["fact_id"]: edge for edge in paged["edges"].values()}
    assert set(facts) == {site for site, _, _ in calls}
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


def test_overlapping_imports_keep_separate_counts_and_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    path = published_import_fixture(tmp_path, native_schema, model=True)
    extended = tmp_path / "extended.sqlite"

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


def test_overlapping_loads_of_one_scope_never_expire_each_other(
    tmp_path: Path, native_schema: str
) -> None:
    """The last page of one load must not remove the pending scope of another load (#2990)."""
    path = published_import_fixture(tmp_path, native_schema, model=True)
    pages = MapScopePages()

    def read(cursor: str) -> Row:
        return query(path, tmp_path, "map", {"limit": 1, "cursor": cursor}, map_pages=pages)

    loads = [[read("")], [read("")]]
    while cursors := [load[-1]["next_cursor"] for load in loads if load[-1]["next_cursor"]]:
        assert len(cursors) == 2
        for load, cursor in zip(loads, cursors, strict=True):
            load.append(read(cursor))
    assert len(loads[0]) >= 2
    assert loads[0] == loads[1]
    assert len([edge for page in loads[0] for edge in page["edges"]]) == loads[0][0]["edge_total"]

    finished = loads[0][-2]["next_cursor"]
    unknown = finished.rpartition(":")[0] + ":99"
    for cursor in (finished, unknown):
        with pytest.raises(ValueError, match="map scope expired"):
            read(cursor)
    live = read("")
    with pytest.raises(ValueError, match="map scope expired"):
        read(unknown)
    assert [read(live["next_cursor"])] == loads[0][1:2]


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
