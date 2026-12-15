# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Hierarchy paging, directory grouping, and layer-group relation decoding."""

from pathlib import Path

import pytest

from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import populate, query
from archkeel.explorer_verdict import VerdictRows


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
    with pytest.raises(ValueError, match="^invalid map view$"):
        query(path, tmp_path, "map", {"view": "Hierarchy"})
    with pytest.raises(ValueError, match="^unknown map parent$"):
        query(path, tmp_path, "map", {"view": "hierarchy", "parent": '["module","system","x"]'})
    with pytest.raises(ValueError, match="^invalid map view$"):
        query(
            path,
            tmp_path,
            "relations",
            {"aggregate": '["system","Hierarchy","","source",null,"call","resolved"]'},
        )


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


def test_directory_contents_keeps_files_and_links_across_the_old_range_limit(
    tmp_path: Path,
) -> None:
    topology = {
        "version": 1,
        "components": [{"id": "lib", "name": "Library", "parent": None}],
        "modules": [
            {"name": f"lib.io.m{i}", "path": f"lib/io/m{i}.py", "component": "lib"}
            for i in range(40)
        ]
        + [{"name": "lib.other", "path": "lib/other.py", "component": "lib"}],
        "edges": [
            {"id": "cross", "source": "lib.io.m0", "target": "lib.io.m39", "resolution": "resolved"}
        ],
    }
    path = tmp_path / "cache" / "directory.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    root = query(path, tmp_path, "map", {"parent": "component:lib", "view": "contents"})
    folder = next(item for item in root["items"] if item["path"] == "lib/io")
    files = query(path, tmp_path, "map", {"parent": folder["id"], "view": "contents", "limit": 200})
    assert {item["path"] for item in files["items"]} == {f"lib/io/m{i}.py" for i in range(40)}
    assert [(edge["source"], edge["target"]) for edge in files["edges"] if edge["drawn"]] == [
        ("module:lib.io.m0", "module:lib.io.m39")
    ]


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
    assert rels["items"][0]["source_name"] == "shop.my_x2d_cli"
    assert rels["items"][0]["target_name"] == "shop.my_x2d_model"
    assert rels["items"][0]["source_display_name"] == "shop.my-cli"
    assert rels["items"][0]["target_display_name"] == "shop.my-model"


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


@pytest.mark.parametrize("text", ["Store", "store"])
def test_exact_symbol_precedes_substrings_across_search_pages(tmp_path: Path, text: str) -> None:
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "pkg", "path": "pkg.py", "component": None}],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": key,
                        "kind": "function",
                        "module": "pkg",
                        "qualified_name": f"pkg.{name}",
                        "evidence_ids": [],
                    }
                    for key, name in (("a", "makeStore"), ("b", "Store"), ("c", "StoreTest"))
                ],
            }
        ],
    }
    (tmp_path / "pkg.py").write_text("def Store(): pass\n")
    snapshot = tmp_path / "search.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    cursor = ""
    for expected in ("Store", "makeStore", "StoreTest"):
        page = query(snapshot, tmp_path, "search", {"text": text, "limit": 1, "cursor": cursor})
        [row] = page["items"]
        assert row["display_name"] == expected
        cursor = page["next_cursor"]
    assert cursor is None
