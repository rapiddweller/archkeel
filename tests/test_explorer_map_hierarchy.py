# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Hierarchy paging, directory grouping, and layer-group relation decoding."""

import shutil
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store

from archkeel.explorer.query.dispatch import query


def _components(
    db: sqlite3.Connection, rows: list[tuple[str, str, str, str | None]], part: str | None = None
) -> None:
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,layer,body) "
        "VALUES (?,?,'component',?,?,?,'{}')",
        [(f"component:{key}", name, parent, part, layer) for key, name, parent, layer in rows],
    )


def _modules(
    db: sqlite3.Connection,
    rows: list[tuple[str, str, str, str | None]],
    part: str | None = None,
) -> None:
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
        "VALUES (?,?,'module',?,?,?,?,'{}')",
        [
            (f"module:{name}", name, f"component:{owner}", part, path, language)
            for name, path, owner, language in rows
        ],
    )


def test_map_hierarchy_paging_and_unknown_calls(tmp_path: Path, native_schema: str) -> None:
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(
            db,
            [
                ("part", "Part", "system", None),
                ("A", "A", "component:part", "business"),
                ("B", "B", "component:part", "business"),
            ],
        )
        _modules(
            db,
            [
                ("a.main", "src/a/main.py", "A", "python"),
                ("a.util", "src/a/sub/util.py", "A", "python"),
                ("b.other", "src/b/other.py", "B", "python"),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'function',?,'{}')",
            [
                ("definition:function", "a.main.f", "module:a.main"),
                ("definition:target", "b.other.g", "module:b.other"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES (?,?,?,?,?,?,?)",
            [
                (
                    "relation:module_import:import",
                    "module:a.main",
                    "module:b.other",
                    "import",
                    "resolved",
                    3,
                    "{}",
                ),
                (
                    "relation:component_import:component-import",
                    "component:A",
                    "component:B",
                    "import",
                    "resolved",
                    1,
                    "{}",
                ),
                (
                    "relation:requires",
                    "component:A",
                    "component:B",
                    "requires",
                    "declared",
                    1,
                    "{}",
                ),
                (
                    "relation:call:unknown-call",
                    "definition:function",
                    None,
                    "call",
                    "unresolved",
                    1,
                    '{"expression":"dynamic()"}',
                ),
                *[
                    (
                        f"relation:call:{key}",
                        "definition:function",
                        "definition:target",
                        "call",
                        "resolved",
                        1,
                        '{"expression":"g()"}',
                    )
                    for key in ("call-site", "second-call")
                ],
            ],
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
    dense_path = tmp_path / "dense.sqlite"
    shutil.copyfile(path, dense_path)
    with sqlite3.connect(dense_path) as db:
        db.execute("UPDATE snapshot_meta SET evidence_key='dense'")
        db.execute("UPDATE element SET layer='storage' WHERE id='component:B'")
        _modules(db, [(f"a.extra{i}", "src/a/main.py", "A", None) for i in range(36)])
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


def test_large_flat_hierarchy_has_a_scoped_find_for_every_module(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "flat.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(db, [("one", "Owner", "system", None)])
        _modules(db, [(f"app.m{i:04d}", "src/same.py", "one", None) for i in range(8200)])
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


def test_system_modules_keeps_both_languages_before_leaf_paging(
    tmp_path: Path, native_schema: str
) -> None:
    parts = [("shell", "python", "py", 40), ("core", "rust", "rs", 2)]
    path = tmp_path / "mixed.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(db, [(owner, owner, "system", None) for owner, _, _, _ in parts])
        _modules(
            db,
            [
                (f"{lang}.module{i}", f"{owner}/module{i}.{ext}", owner, lang)
                for owner, lang, ext, count in parts
                for i in range(count)
            ],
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
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "directory.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(db, [("lib", "Library", "system", None)])
        _modules(
            db,
            [(f"lib.io.m{i}", f"lib/io/m{i}.py", "lib", None) for i in range(40)]
            + [("lib.other", "lib/other.py", "lib", None)],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('cross','module:lib.io.m0','module:lib.io.m39','import','resolved','{}')"
        )
    root = query(path, tmp_path, "map", {"parent": "component:lib", "view": "contents"})
    folder = next(item for item in root["items"] if item["path"] == "lib/io")
    files = query(path, tmp_path, "map", {"parent": folder["id"], "view": "contents", "limit": 200})
    assert {item["path"] for item in files["items"]} == {f"lib/io/m{i}.py" for i in range(40)}
    assert [(edge["source"], edge["target"]) for edge in files["edges"] if edge["drawn"]] == [
        ("module:lib.io.m0", "module:lib.io.m39")
    ]


def test_large_branch_uses_existing_directories_before_file_groups(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "folders.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(db, [("owner", "Owner", "system", None)])
        _modules(
            db,
            [
                (f"app.part{folder:02}.file{i}", f"src/part{folder:02}/file{i}.py", "owner", None)
                for folder in range(20)
                for i in range(2)
            ],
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
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "layers.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(
            db,
            [
                ("shop", "Shop", "system", None),
                ("cli", "CLI", "component:shop", "Edge"),
                ("model", "Model", "component:shop", "Core"),
            ],
        )
        _modules(
            db,
            [
                ("shop.my_x2d_cli", "src/my-cli.ts", "cli", None),
                ("shop.my_x2d_model", "src/my-model.ts", "model", None),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES ('e1','module:shop.my_x2d_cli','module:shop.my_x2d_model','import',"
            "'resolved','shop.my_x2d_cli','shop.my_x2d_model','{}')"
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


def test_unscanned_part_components_have_null_module_count(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "parts.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'part','system','{}')",
            [("part:scanned", "Scanned"), ("part:unscanned", "Unscanned")],
        )
        _components(
            db,
            [("used", "Used", "part:scanned", None), ("empty", "Empty", "part:scanned", None)],
            "scanned",
        )
        _components(db, [("skipped", "Skipped", "part:unscanned", None)], "unscanned")
        _modules(db, [("scanned.mod", "scanned/mod.py", "used", None)], "scanned")
        db.execute("INSERT INTO coverage_part(part,language) VALUES ('scanned','python')")
    scanned_scene = query(path, tmp_path, "map", {"parent": "part:scanned"})
    scanned_counts = {item["id"]: item["module_count"] for item in scanned_scene["items"]}
    assert scanned_counts == {"component:used": 1, "component:empty": 0}
    scanned_direct = {item["id"]: item["direct_module_count"] for item in scanned_scene["items"]}
    assert scanned_direct == {"component:used": 1, "component:empty": 0}
    unscanned_scene = query(path, tmp_path, "map", {"parent": "part:unscanned"})
    assert unscanned_scene["items"][0]["module_count"] is None
    assert unscanned_scene["items"][0]["direct_module_count"] is None
    assert unscanned_scene["items"][0]["direct_child_count"] == 0


def test_adapter_direct_vs_subtree_and_child_counts(tmp_path: Path, native_schema: str) -> None:
    """Issue #3338 fixture: 1 adapter, 2 child packages, and 1 grandchild."""
    path = tmp_path / "adapter.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:app','App','part','system','{}')"
        )
        _components(
            db,
            [
                ("adapter", "Adapter", "part:app", None),
                ("child_a", "Child A", "component:adapter", None),
                ("child_b", "Child B", "component:adapter", None),
                ("grandchild", "Grandchild", "component:child_a", None),
                ("empty_parent", "Empty Parent", "part:app", None),
                ("leaf_x", "Leaf X", "component:empty_parent", None),
                ("leaf_y", "Leaf Y", "component:empty_parent", None),
            ],
            "app",
        )
        _modules(
            db,
            [
                ("app.adapter", "app/adapter.py", "adapter", None),
                ("app.child_a", "app/child_a/__init__.py", "child_a", None),
                ("app.child_b", "app/child_b/__init__.py", "child_b", None),
                ("app.child_a.grandchild", "app/child_a/grandchild.py", "grandchild", None),
                ("app.leaf_x", "app/leaf_x.py", "leaf_x", None),
                ("app.leaf_y", "app/leaf_y.py", "leaf_y", None),
            ],
            "app",
        )
        db.execute("INSERT INTO coverage_part(part,language) VALUES ('app','python')")

    root_scene = query(path, tmp_path, "map", {"parent": "part:app", "view": "components"})
    by_id = {item["id"]: item for item in root_scene["items"]}
    adapter = by_id["component:adapter"]
    assert adapter["direct_module_count"] == 1
    assert adapter["module_count"] == 4
    assert adapter["direct_child_count"] == 2
    empty_parent = by_id["component:empty_parent"]
    assert empty_parent["direct_module_count"] == 0
    assert empty_parent["module_count"] == 2
    assert empty_parent["direct_child_count"] == 2

    adapter_contents = query(
        path, tmp_path, "map", {"parent": "component:adapter", "view": "contents"}
    )
    direct_mods = [item for item in adapter_contents["items"] if item["kind"] == "module"]
    assert [item["path"] for item in direct_mods] == ["app/adapter.py"]
    chain_adapter = next(
        item for item in adapter_contents["scope_chain"] if item["id"] == "component:adapter"
    )
    assert (
        chain_adapter["direct_module_count"],
        chain_adapter["module_count"],
        chain_adapter["direct_child_count"],
    ) == (1, 4, 2)
    children = {
        item["id"]: (item["direct_module_count"], item["module_count"], item["direct_child_count"])
        for item in adapter_contents["items"]
        if item["kind"] == "component"
    }
    assert children == {
        "component:child_a": (1, 2, 1),
        "component:child_b": (1, 1, 0),
    }

    # Verify `children` query (used by architecture tree & DesignInspector) carries the same counts.
    tree_children = query(path, tmp_path, "children", {"parent": "component:adapter"})
    assert {
        item["id"]: (item["direct_module_count"], item["module_count"], item["direct_child_count"])
        for item in tree_children["items"]
        if item["kind"] == "component"
    } == {
        "component:child_a": (1, 2, 1),
        "component:child_b": (1, 1, 0),
    }

    # Verify each file appears once across all component owners in recursive module view.
    all_modules = query(path, tmp_path, "map", {"parent": "component:adapter", "view": "modules"})
    mod_paths = [item["path"] for item in all_modules["items"] if item["kind"] == "module"]
    assert len(mod_paths) == len(set(mod_paths)) == 4
    assert all_modules["module_total"] == 4


def test_target_map_marks_direct_module_count_none_and_keeps_scope_chain_on_page_two(
    tmp_path: Path, native_schema: str
) -> None:
    from test_explorer_identity import _store

    path = tmp_path / "target_counts.sqlite"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind="target", revision="digest", root=tmp_path)
        _components(
            db,
            [
                ("adapter", "Adapter", "system", None),
                ("child_a", "Child A", "component:adapter", None),
                ("child_b", "Child B", "component:adapter", None),
            ],
            "app",
        )
    page1 = query(path, tmp_path, "map", {"parent": "component:adapter", "limit": "1"})
    assert page1["items"][0]["direct_module_count"] is None
    assert page1["items"][0]["module_count"] is None
    assert page1["next_cursor"]
    page2 = query(
        path,
        tmp_path,
        "map",
        {"parent": "component:adapter", "limit": "1", "cursor": page1["next_cursor"]},
    )
    chain_ids = [item["id"] for item in page2["scope_chain"]]
    assert "component:adapter" in chain_ids
    chain_adapter = next(item for item in page2["scope_chain"] if item["id"] == "component:adapter")
    assert chain_adapter["direct_module_count"] is None
    assert chain_adapter["module_count"] is None
    assert chain_adapter["direct_child_count"] == 2

    # Target `children` query must keep source module counts None and publish declared child counts.
    target_children = query(path, tmp_path, "children", {"parent": "system"})
    target_adapter = next(
        item for item in target_children["items"] if item["id"] == "component:adapter"
    )
    assert target_adapter["direct_module_count"] is None
    assert target_adapter["module_count"] is None
    assert target_adapter["direct_child_count"] == 2


def test_cached_map_page_two_hide_tests_excludes_test_modules_from_scope_chain_counts(
    tmp_path: Path, native_schema: str
) -> None:
    """Page 2 of a cached MapScopePages read with hide_tests=True re-applies hide_test_paths."""
    from archkeel.explorer.map.views import MapScopePages, map_view

    path = tmp_path / "hide_tests_pages.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _components(
            db,
            [
                ("adapter", "Adapter", "system", None),
                ("child_a", "Child A", "component:adapter", None),
                ("child_b", "Child B", "component:adapter", None),
            ],
            "app",
        )
        _modules(
            db,
            [
                ("app.adapter", "app/adapter.py", "adapter", "python"),
                ("app.test_adapter", "app/test_adapter.py", "adapter", "python"),
            ],
            "app",
        )
        db.execute("UPDATE element SET is_test=1 WHERE id='module:app.test_adapter'")
        db.execute("INSERT INTO coverage_part(part,language) VALUES ('app','python')")

    pages = MapScopePages()
    with sqlite3.connect(path) as db1:
        page1 = map_view(
            db1,
            "snap-1",
            "component:adapter",
            "components",
            "",
            1,
            pages=pages,
            hide_tests=True,
        )
    assert page1["next_cursor"]
    chain1 = next(item for item in page1["scope_chain"] if item["id"] == "component:adapter")
    assert (chain1["direct_module_count"], chain1["module_count"]) == (1, 1)

    # Fresh connection simulates a second HTTP/MCP request hitting the cached projection.
    with sqlite3.connect(path) as db2:
        page2 = map_view(
            db2,
            "snap-1",
            "component:adapter",
            "components",
            str(page1["next_cursor"]),
            1,
            pages=pages,
            hide_tests=True,
        )
    chain2 = next(item for item in page2["scope_chain"] if item["id"] == "component:adapter")
    assert (chain2["direct_module_count"], chain2["module_count"]) == (1, 1)


def test_initializer_parent_with_multiple_descendants_counts_each_file_once(
    tmp_path: Path, native_schema: str
) -> None:
    """Parent with one __init__.py directly owned and multiple descendants."""
    path = tmp_path / "pkg_init.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:app','App','part','system','{}')"
        )
        _components(
            db,
            [
                ("pkg_init", "Pkg Init", "part:app", None),
                ("sub_a", "Sub A", "component:pkg_init", None),
                ("sub_b", "Sub B", "component:pkg_init", None),
                ("sub_a_leaf", "Sub A Leaf", "component:sub_a", None),
            ],
            "app",
        )
        _modules(
            db,
            [
                ("app.pkg_init", "app/pkg_init/__init__.py", "pkg_init", None),
                ("app.pkg_init.sub_a", "app/pkg_init/sub_a.py", "sub_a", None),
                ("app.pkg_init.sub_b", "app/pkg_init/sub_b.py", "sub_b", None),
                ("app.pkg_init.sub_a.leaf", "app/pkg_init/sub_a/leaf.py", "sub_a_leaf", None),
            ],
            "app",
        )
        db.execute("INSERT INTO coverage_part(part,language) VALUES ('app','python')")

    root = query(path, tmp_path, "map", {"parent": "part:app", "view": "components"})
    pkg = next(item for item in root["items"] if item["id"] == "component:pkg_init")
    assert (pkg["direct_module_count"], pkg["module_count"], pkg["direct_child_count"]) == (1, 4, 2)

    sub_scene = query(path, tmp_path, "map", {"parent": "component:pkg_init", "view": "components"})
    sub_a_scene = query(path, tmp_path, "map", {"parent": "component:sub_a", "view": "components"})
    descendants = [
        *(item for item in sub_scene["items"] if item["kind"] == "component"),
        *(item for item in sub_a_scene["items"] if item["kind"] == "component"),
    ]
    assert sum(item["direct_module_count"] for item in [pkg, *descendants]) == pkg["module_count"]

    all_mods = query(path, tmp_path, "map", {"parent": "component:pkg_init", "view": "modules"})
    mod_paths = [item["path"] for item in all_mods["items"] if item["kind"] == "module"]
    assert len(mod_paths) == len(set(mod_paths)) == 4


def test_map_node_row_accepts_null_component_counts() -> None:
    from archkeel.explorer.map.nodes import map_node_row

    row = (
        "component:unscanned",
        "Unscanned",
        "component",
        "system",
        "app",
        None,
        None,
        None,
        None,
        '{"module_count": null, "direct_module_count": null, "direct_child_count": null}',
    )
    node = map_node_row(row)
    assert node["module_count"] is None
    assert node["direct_module_count"] is None
    assert node["direct_child_count"] is None
