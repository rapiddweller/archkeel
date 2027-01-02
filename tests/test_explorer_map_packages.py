# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression tests for component call rollup (#2533) and collapsed Python packages (P1-1)."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store

from archkeel.explorer.query.dispatch import query

pytestmark = pytest.mark.usefixtures("studio_assets")


def _modules(
    db: sqlite3.Connection,
    rows: list[tuple[str, str, str, str, str | None]],
    part: str | None = None,
) -> None:
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
        "VALUES (?,?,'module',?,?,?,?,'{}')",
        [(key, name, parent, part, path, language) for key, name, path, parent, language in rows],
    )


def test_component_calls_roll_up_from_explorer_part_module_twins(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "calls.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:shell','Shell','part','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,"
            "'component',?,'shell','{}')",
            [
                ("component:top", "Top", "part:shell"),
                ("component:cli", "CLI", "component:top"),
                ("component:api", "API", "component:top"),
                ("component:store", "Store", "part:shell"),
            ],
        )
        for name, path, owner, definition in (
            ("shell.a", "src/shell/a.py", "cli", "run"),
            ("shell.b", "src/shell/b.py", "api", "handle"),
            ("frame.c", "src/frame/c.py", "store", "save"),
        ):
            twin = f"module@{name}"
            _modules(
                db,
                [
                    (f"module:{name}", name, path, f"component:{owner}", "python"),
                    (twin, name, path, "system", "python"),
                ],
                "shell",
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,body) "
                "VALUES (?,?,'function',?,'shell','{}')",
                (f"definition:{definition}", f"{name}.{definition}", twin),
            )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES (?,'definition:run',?,'call','shell','resolved','{}')",
            [("call-internal", "definition:handle"), ("call-cross", "definition:save")],
        )

    part_map = query(snap, tmp_path, "map", {"parent": "part:shell", "view": "components"})
    part_calls = [
        (edge["source"], edge["target"], edge["count"])
        for edge in part_map["edges"]
        if edge["kind"] == "call" and edge["drawn"]
    ]
    assert part_calls == [("component:top", "component:store", 1)]

    top_map = query(snap, tmp_path, "map", {"parent": "component:top", "view": "contents"})
    top_calls = [
        (edge["source"], edge["target"], edge["count"])
        for edge in top_map["edges"]
        if edge["kind"] == "call" and edge["drawn"]
    ]
    assert ("component:cli", "component:api", 1) in top_calls


def test_dense_python_component_collapses_packages_with_breadcrumbs(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "packages.sqlite"
    packages = ("clients", "data_sources", "exporters", "util")
    modules = [
        (
            f"module:io.{pkg}.mod_{i}",
            f"io.{pkg}.mod_{i}",
            f"src/io/{pkg}/mod_{i}.py",
            "component:io",
            "python",
        )
        for pkg in packages
        for i in range(6)
    ]
    modules.append(("module:io.facade", "io.facade", "src/io/facade.py", "component:io", "python"))
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:io','IO','component','system','{}')"
        )
        _modules(db, modules)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'function',?,'{}')",
            [
                (f"definition:{pkg}", f"io.{pkg}.mod_0.run", f"module:io.{pkg}.mod_0")
                for pkg in ("clients", "exporters")
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp-1','module:io.clients.mod_0','module:io.exporters.mod_0',"
            "'import','resolved','{}')"
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('call-pkg','definition:clients','definition:exporters','call','resolved','{}')"
        )

    page = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    assert page["view"] == "contents"
    dirs = [item for item in page["items"] if item["kind"] == "directory"]
    mods = [item for item in page["items"] if item["kind"] == "module"]
    assert [d["name"] for d in dirs] == ["clients", "data_sources", "exporters", "util"]
    assert all(d.get("collapsed") is True for d in dirs)
    assert [m["name"] for m in mods] == ["io.facade"]

    drawn_imports = [
        (e["source"], e["target"]) for e in page["edges"] if e["kind"] == "import" and e["drawn"]
    ]
    drawn_calls = [
        (e["source"], e["target"]) for e in page["edges"] if e["kind"] == "call" and e["drawn"]
    ]
    exporters_dir = next(d for d in dirs if d["name"] == "exporters")
    clients_dir = next(d for d in dirs if d["name"] == "clients")
    assert drawn_imports == [(clients_dir["id"], exporters_dir["id"])]
    assert drawn_calls == [(clients_dir["id"], exporters_dir["id"])]

    drill = query(snap, tmp_path, "map", {"parent": exporters_dir["id"], "view": "contents"})
    assert drill["view"] == "contents"
    assert len(drill["items"]) == 6
    assert [item["name"] for item in drill["items"]] == [f"io.exporters.mod_{i}" for i in range(6)]
    assert [c["name"] for c in drill["scope_chain"]] == ["IO", "exporters"]


def test_small_component_stays_flat_without_forced_collapse(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "small.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:io','IO','component','system','{}')"
        )
        _modules(
            db,
            [
                (
                    f"module:io.{pkg}.one",
                    f"io.{pkg}.one",
                    f"src/io/{pkg}/one.py",
                    "component:io",
                    "python",
                )
                for pkg in ("clients", "exporters")
            ],
        )
    page = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    assert page["view"] == "contents"
    assert [item["kind"] for item in page["items"]] == ["module", "module"]


@pytest.mark.parametrize("extension", ["py", "ts", "rs"])
def test_small_contents_group_direct_modules_without_moving_components(
    tmp_path: Path, extension: str, native_schema: str
) -> None:
    snapshot = tmp_path / "small.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [("component:io", "IO", "system"), ("component:api", "API", "component:io")],
        )
        _modules(
            db,
            [
                (
                    f"module:{folder}.index",
                    f"{folder}.index",
                    f"src/{folder}/index.{extension}",
                    "component:io",
                    None,
                )
                for folder in ("reader", "writer")
            ],
        )
    page = query(snapshot, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    folders = {node["id"]: node["path"] for node in page["groups"]}
    assert set(folders.values()) == {"src/reader", "src/writer"}
    for node in page["items"]:
        if node["kind"] == "component":
            assert node["parent"] == "component:io"
            continue
        assert node["path"] == f"{folders[node['parent']]}/index.{extension}"
        child = query(snapshot, tmp_path, "map", {"parent": node["parent"], "view": "contents"})
        assert [item["id"] for item in child["items"]] == [node["id"]]


def test_component_language_summary_keeps_mixed_and_unknown_descendants(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "languages.sqlite"
    mixed = json.dumps({"languages": ["python", "rust", "typescript"], "language_unknown": True})
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,?)",
            [
                ("component:root", "Root", "system", mixed),
                ("component:child", "Child", "component:root", "{}"),
                ("component:leaf", "Leaf", "component:child", "{}"),
            ],
        )
        _modules(
            db,
            [
                ("module:a", "a", "a", "component:root", "python"),
                ("module:b", "b", "b", "component:child", "typescript"),
                ("module:c", "c", "c", "component:leaf", "rust"),
                ("module:d", "d", "d.rs", "component:leaf", None),
            ],
        )
    page = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    (root,) = page["items"]
    assert root["module_count"] == 4
    assert root["languages"] == ["python", "rust", "typescript"]
    assert root["language_unknown"] and root["language"] is None


def test_expanded_map_one_import_control_both_siblings_no_double_counting(
    tmp_path: Path, native_schema: str
) -> None:
    """Option A (Q02/Q15/Q21): 1 import A->B (a->b) stays weight 1 across every expansion order."""
    from archkeel.explorer.http.state import parse_api_args

    snap = tmp_path / "one_import_control.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [
                ("component:A", "A", "system"),
                ("component:A.a", "a", "component:A"),
                ("component:B", "B", "system"),
                ("component:B.b", "b", "component:B"),
            ],
        )
        _modules(
            db,
            [
                ("module:a", "a", "src/a.py", "component:A.a", "python"),
                ("module:b", "b", "src/b.py", "component:B.b", "python"),
            ],
        )
        # Real verified snapshots publish both module import (priority=0) and component rollup (1).
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES (?,?,?,'import','resolved',1,'{}')",
            [
                ("imp-mod", "module:a", "module:b"),
                ("imp-comp", "component:A", "component:B"),
            ],
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
            "aggregate,relation_id,aggregate_id) VALUES "
            "(1,'component:A','component:B','import','resolved',1,1,'imp-mod',"
            '\'["system","components","","component:A","component:B","import","resolved",false]\')'
        )

    cases = [
        ((), ("component:A", "component:B")),
        (("component:A",), ("component:A.a", "component:B")),
        (("component:B",), ("component:A", "component:B.b")),
        (("component:A", "component:B"), ("component:A.a", "component:B.b")),
        (("component:B", "component:A"), ("component:A.a", "component:B.b")),
    ]
    for expanded, expected_pair in cases:
        args: dict[str, object] = {"parent": "system", "view": "components"}
        if expanded:
            args["expanded"] = list(expanded)
        page = query(snap, tmp_path, "map", args)
        imports = [edge for edge in page["edges"] if edge["kind"] == "import"]
        assert [(e["source"], e["target"], e["count"]) for e in imports] == [(*expected_pair, 1)], (
            expanded,
            imports,
        )
        assert imports[0]["scope_class"] == "internal"
        assert imports[0]["drawn"] is True
        assert imports[0]["id"] == "imp-mod"
        assert len({e["id"] for e in page["edges"]}) == len(page["edges"])
        agg = query(snap, tmp_path, "relations", {"aggregate": imports[0]["aggregate_id"]})
        assert agg["count"] == 1
        assert agg["total"] == 2
        assert {item["id"] for item in agg["items"]} == {"imp-mod", "imp-comp"}
        assert {row["source_kind"]: row["count"] for row in agg["origin_counts"]} == {
            "component": 1,
            "module": 1,
        }

    parsed = parse_api_args(
        "map",
        "parent=system&view=components&expanded=component:A&expanded=component:B&expanded=component:A",
    )
    assert parsed["expanded"] == ["component:A", "component:B"]
    with pytest.raises(ValueError, match="repeated argument"):
        parse_api_args("map", "parent=system&parent=other")
    with pytest.raises(ValueError, match="repeated argument"):
        parse_api_args("search", "expanded=component:A&expanded=component:B")

    # Evidence preservation (Q21): when ONLY a component rollup exists, expanding keeps it.
    rollup_only = tmp_path / "rollup_only.sqlite"
    with sqlite3.connect(rollup_only) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [
                ("component:A", "A", "system"),
                ("component:A.a", "a", "component:A"),
                ("component:B", "B", "system"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('imp-comp','component:A','component:B','import','resolved',1,'{}')"
        )
    page = query(
        rollup_only,
        tmp_path,
        "map",
        {"parent": "system", "view": "components", "expanded": ["component:A"]},
    )
    imports = [edge for edge in page["edges"] if edge["kind"] == "import"]
    assert [(e["source"], e["target"], e["count"]) for e in imports] == [
        ("component:A", "component:B", 1)
    ]


def test_expanded_map_enclosing_scope_class_is_internal_not_boundary(
    tmp_path: Path, native_schema: str
) -> None:
    """Expanding core inside System keeps core.a -> ui classified as internal, not boundary."""
    snap = tmp_path / "core_ui_internal.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [
                ("component:core", "core", "system"),
                ("component:core.a", "a", "component:core"),
                ("component:ui", "ui", "system"),
            ],
        )
        _modules(
            db,
            [
                ("module:core.a.mod", "core.a.mod", "src/core/a.py", "component:core.a", "python"),
                ("module:ui.mod", "ui.mod", "src/ui/mod.py", "component:ui", "python"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('imp-core-ui','module:core.a.mod','module:ui.mod','import','resolved',1,'{}')"
        )

    page = query(
        snap,
        tmp_path,
        "map",
        {"parent": "system", "view": "components", "expanded": ["component:core"]},
    )
    assert [g["id"] for g in page["groups"]] == ["component:core"]
    (edge,) = [e for e in page["edges"] if e["kind"] == "import"]
    assert (edge["source"], edge["target"], edge["count"]) == (
        "component:core.a",
        "component:ui",
        1,
    )
    assert edge["scope_class"] == "internal"
    assert edge["drawn"] is True
    assert page["scope_counts"]["internal"]["drawn"] == 1
    assert page["scope_counts"]["boundary"]["drawn"] == 0
    assert page["stubs"] == []


def test_expanded_map_call_internal_matches_open_and_refines_cross_call(
    tmp_path: Path, native_schema: str
) -> None:
    """Expanding top in part:shell draws cli -> api matching Open and refines cli -> store."""
    snap = tmp_path / "calls_expanded.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:shell','Shell','part','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,"
            "'component',?,'shell','{}')",
            [
                ("component:top", "Top", "part:shell"),
                ("component:cli", "CLI", "component:top"),
                ("component:api", "API", "component:top"),
                ("component:store", "Store", "part:shell"),
            ],
        )
        for name, path, owner, definition in (
            ("shell.a", "src/shell/a.py", "cli", "run"),
            ("shell.b", "src/shell/b.py", "api", "handle"),
            ("frame.c", "src/frame/c.py", "store", "save"),
        ):
            twin = f"module@{name}"
            _modules(
                db,
                [
                    (f"module:{name}", name, path, f"component:{owner}", "python"),
                    (twin, name, path, "system", "python"),
                ],
                "shell",
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,body) "
                "VALUES (?,?,'function',?,'shell','{}')",
                (f"definition:{definition}", f"{name}.{definition}", twin),
            )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES (?,'definition:run',?,'call','shell','resolved','{}')",
            [("call-internal", "definition:handle"), ("call-cross", "definition:save")],
        )

    expanded_map = query(
        snap,
        tmp_path,
        "map",
        {"parent": "part:shell", "view": "components", "expanded": ["component:top"]},
    )
    opened_map = query(snap, tmp_path, "map", {"parent": "component:top", "view": "contents"})
    drawn_calls = sorted(
        (e["id"], e["source"], e["target"], e["count"], e["scope_class"])
        for e in expanded_map["edges"]
        if e["kind"] == "call" and e["drawn"]
    )
    assert drawn_calls == [
        ("call-cross", "component:cli", "component:store", 1, "internal"),
        ("call-internal", "component:cli", "component:api", 1, "internal"),
    ]
    assert expanded_map["stubs"] == []
    opened_internal = next(
        e
        for e in opened_map["edges"]
        if e["source"] == "component:cli" and e["target"] == "component:api"
    )
    expanded_internal = next(
        e
        for e in expanded_map["edges"]
        if e["source"] == "component:cli" and e["target"] == "component:api"
    )
    assert expanded_internal["id"] == opened_internal["id"] == "call-internal"
    assert expanded_internal["count"] == opened_internal["count"] == 1
    for edge in expanded_map["edges"]:
        agg = query(snap, tmp_path, "relations", {"aggregate": edge["aggregate_id"]})
        assert agg["total"] == 1 and agg["count"] == 1
        assert [item["id"] for item in agg["items"]] == [edge["id"]]


def test_expanded_collapsed_directory_drops_stale_aliases_without_duplicating_edges(
    tmp_path: Path, native_schema: str
) -> None:
    """Expanding a collapsed directory drops collapsed-card aliases so edges are never doubled."""
    snap = tmp_path / "dense_dir_expand.sqlite"
    packages = ("clients", "data_sources", "exporters", "util")
    modules = [
        (
            f"module:io.{pkg}.mod_{i}",
            f"io.{pkg}.mod_{i}",
            f"src/io/{pkg}/mod_{i}.py",
            "component:io",
            "python",
        )
        for pkg in packages
        for i in range(6)
    ]
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:io','IO','component','system','{}')"
        )
        _modules(db, modules)
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('imp-1','module:io.clients.mod_0','module:io.exporters.mod_0',"
            "'import','resolved','{}')"
        )

    base = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    clients_dir = next(item for item in base["items"] if item["name"] == "clients")
    exporters_dir = next(item for item in base["items"] if item["name"] == "exporters")
    expanded = query(
        snap,
        tmp_path,
        "map",
        {"parent": "component:io", "view": "contents", "expanded": [clients_dir["id"]]},
    )
    assert any(group["id"] == clients_dir["id"] for group in expanded["groups"])
    imports = [edge for edge in expanded["edges"] if edge["kind"] == "import"]
    assert [(e["source"], e["target"], e["count"]) for e in imports] == [
        ("module:io.clients.mod_0", exporters_dir["id"], 1)
    ]


def test_expanding_synthetic_layer_group_preserves_architectural_parent(
    tmp_path: Path, native_schema: str
) -> None:
    """Q03/Q21: expanding a layer card keeps component C's architectural parent == part:p."""
    snap = tmp_path / "layer_expand_parent.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:p','P','part','system','{}')"
        )
        db.execute("INSERT INTO declared_layers(seq,part,layers_json) VALUES (1,'p','[\"core\"]')")
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,layer,body) "
            "VALUES (?,?,'component',?,?,?,'{}')",
            [
                ("component:C", "C", "part:p", "p", "core"),
                ("component:C.sub", "sub", "component:C", "p", None),
            ],
        )
        _modules(db, [("p.c.sub", "p.c.sub", "src/p/c/sub.py", "component:C.sub", "python")], "p")

    layer_id = '["layer","part:p","core"]'

    # 1. Before layer expansion: C retains architectural parent == "part:p" and visual layer_group.
    before = query(snap, tmp_path, "map", {"parent": "part:p", "view": "components"})
    comp_before = next(item for item in before["items"] if item["id"] == "component:C")
    assert comp_before["parent"] == "part:p"
    assert comp_before["layer_group"] == layer_id

    # 2. Expanding the synthetic layer card in hierarchy view keeps C's parent == "part:p".
    layer_expanded = query(
        snap,
        tmp_path,
        "map",
        {"parent": "part:p", "view": "hierarchy", "expanded": [layer_id]},
    )
    assert any(group["id"] == layer_id for group in layer_expanded["groups"])
    comp_after_layer = next(item for item in layer_expanded["items"] if item["id"] == "component:C")
    assert comp_after_layer["parent"] == "part:p"
    assert comp_after_layer["layer_group"] == layer_id

    # 3. Subsequently expanding C keeps C's parent == "part:p" and C.sub's parent == "component:C".
    both_expanded = query(
        snap,
        tmp_path,
        "map",
        {"parent": "part:p", "view": "hierarchy", "expanded": [layer_id, "component:C"]},
    )
    comp_group = next(group for group in both_expanded["groups"] if group["id"] == "component:C")
    assert comp_group["parent"] == "part:p"
    assert comp_group["layer_group"] == layer_id
    child_sub = next(item for item in both_expanded["items"] if item["id"] == "component:C.sub")
    assert child_sub["parent"] == "component:C"


def test_expanded_map_budget_reserves_cursor_slots_within_http_limit(
    tmp_path: Path, native_schema: str
) -> None:
    """Macroscope Blocker 1: max expanded request + continuation cursor stays within 64 fields."""
    from concurrent.futures import ThreadPoolExecutor
    from urllib.error import HTTPError
    from urllib.parse import urlencode
    from urllib.request import urlopen

    from archkeel.explorer.http.server import StudioServer
    from archkeel.explorer.http.state import parse_api_args
    from archkeel.explorer.query.projections import (
        MAX_EXPANDED_IDS,
        MAX_EXPANDED_JSON_CHARS,
        expanded_arg,
    )

    assert MAX_EXPANDED_IDS == 32
    assert MAX_EXPANDED_JSON_CHARS == 600

    snap = tmp_path / "expanded_cursor_budget.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        for i in range(MAX_EXPANDED_IDS + 1):
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) "
                "VALUES (?,?,'component','system','{}')",
                (f"c:{i:02d}", f"c{i:02d}"),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
                (f"c:{i:02d}.x", f"x{i:02d}", f"c:{i:02d}"),
            )

    max_ids = [f"c:{i:02d}" for i in range(MAX_EXPANDED_IDS)]
    assert len(json.dumps(max_ids, separators=(",", ":"))) <= MAX_EXPANDED_JSON_CHARS
    full_params: list[tuple[str, str]] = [
        ("parent", "system"),
        ("view", "components"),
        ("focus", ""),
        ("cursor", "0" * 64 + ":5"),
        ("limit", "5"),
        ("hide_tests", "0"),
        ("snapshot", snap.stem),
        *[("expanded", scope_id) for scope_id in max_ids],
    ]
    assert len(full_params) < 64
    parsed = parse_api_args("map", urlencode(full_params))
    assert expanded_arg(parsed) == tuple(max_ids)

    too_many = [*max_ids, f"c:{MAX_EXPANDED_IDS:02d}"]
    with pytest.raises(ValueError, match="maximum 32"):
        expanded_arg({"expanded": too_many})
    with pytest.raises(ValueError, match="maximum 32"):
        query(
            snap, tmp_path, "map", {"parent": "system", "view": "components", "expanded": too_many}
        )

    # Live HTTP pagination with max expanded IDs + cursor returns 200; 33 IDs returns 400.
    with StudioServer(snap, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        url = f"http://127.0.0.1:{server.server_port}"
        try:
            page1_query = urlencode(
                [
                    ("parent", "system"),
                    ("view", "components"),
                    ("limit", "5"),
                    *[("expanded", scope_id) for scope_id in max_ids],
                ]
            )
            with urlopen(f"{url}/api/v1/map?{page1_query}") as resp1:
                assert resp1.status == 200
                page1 = json.loads(resp1.read())
            cursor = page1["next_cursor"]
            assert isinstance(cursor, str) and cursor

            page2_query = urlencode(
                [
                    ("parent", "system"),
                    ("view", "components"),
                    ("limit", "5"),
                    ("cursor", cursor),
                    *[("expanded", scope_id) for scope_id in max_ids],
                ]
            )
            with urlopen(f"{url}/api/v1/map?{page2_query}") as resp2:
                assert resp2.status == 200
                page2 = json.loads(resp2.read())
            assert len(page2["items"]) == 5

            over_query = urlencode(
                [
                    ("parent", "system"),
                    ("view", "components"),
                    *[("expanded", scope_id) for scope_id in too_many],
                ]
            )
            with pytest.raises(HTTPError) as exc_info:
                urlopen(f"{url}/api/v1/map?{over_query}")
            assert exc_info.value.code == 400
        finally:
            server.shutdown()
            running.result()


def test_expanded_map_aggregate_url_stays_under_4096_and_rejects_oversized_payloads(
    tmp_path: Path, native_schema: str
) -> None:
    """Macroscope Blocker 2: emitted aggregate URL stays < 4096 chars; oversized fails cleanly."""
    from concurrent.futures import ThreadPoolExecutor
    from urllib.error import HTTPError
    from urllib.parse import urlencode
    from urllib.request import urlopen

    from archkeel.explorer.http.server import StudioServer
    from archkeel.explorer.query.projections import (
        MAX_EXPANDED_JSON_CHARS,
        expanded_arg,
    )

    snap = tmp_path / "expanded_aggregate_budget.sqlite"
    # Craft expanded IDs with percent-encoded punctuation (`:`, `/`, `[`, `]`, `"`) at 600 chars.
    heavy_ids = [f'["dir","component:pkg/sub/{i:02d}"]' for i in range(15)]
    heavy_json = json.dumps(heavy_ids, separators=(",", ":"))
    assert len(heavy_json) <= MAX_EXPANDED_JSON_CHARS
    # Pad the last entry so serialized JSON sits at the exact 600-char boundary.
    slack = MAX_EXPANDED_JSON_CHARS - len(heavy_json)
    exact_max_ids = [*heavy_ids[:-1], heavy_ids[-1] + ("/" * slack)]
    assert len(json.dumps(exact_max_ids, separators=(",", ":"))) == MAX_EXPANDED_JSON_CHARS
    one_over_ids = [*exact_max_ids[:-1], exact_max_ids[-1] + "/"]
    assert len(json.dumps(one_over_ids, separators=(",", ":"))) == MAX_EXPANDED_JSON_CHARS + 1

    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [
                (exact_max_ids[0], "A", "system"),
                (f"{exact_max_ids[0]}.child", "A.child", exact_max_ids[0]),
                ("component:target/service:v2", "B", "system"),
            ],
        )
        _modules(
            db,
            [
                (
                    "module:pkg/sub/a_mod",
                    "pkg.sub.a_mod",
                    "src/pkg/sub/a_mod.py",
                    f"{exact_max_ids[0]}.child",
                    "python",
                ),
                (
                    "module:target/service/b_mod",
                    "target.service.b_mod",
                    "src/target/service/b_mod.py",
                    "component:target/service:v2",
                    "python",
                ),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('imp-heavy','module:pkg/sub/a_mod','module:target/service/b_mod',"
            "'import','resolved',1,'{}')"
        )

    assert expanded_arg({"expanded": exact_max_ids}) == tuple(exact_max_ids)
    with pytest.raises(ValueError, match="transport budget"):
        expanded_arg({"expanded": one_over_ids})
    with pytest.raises(ValueError, match="transport budget"):
        query(
            snap,
            tmp_path,
            "map",
            {"parent": "system", "view": "components", "expanded": one_over_ids},
        )
    with pytest.raises(ValueError, match="transport budget"):
        expanded_arg({"expanded": ["x" * (MAX_EXPANDED_JSON_CHARS + 1)]})

    with StudioServer(snap, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        url = f"http://127.0.0.1:{server.server_port}"
        try:
            ok_query = urlencode(
                [
                    ("parent", "system"),
                    ("view", "components"),
                    *[("expanded", scope_id) for scope_id in exact_max_ids],
                ]
            )
            with urlopen(f"{url}/api/v1/map?{ok_query}") as resp:
                assert resp.status == 200
                page = json.loads(resp.read())
            (edge,) = [e for e in page["edges"] if e["kind"] == "import"]
            rel_path = "/api/v1/relations?" + urlencode(
                {"aggregate": edge["aggregate_id"], "limit": "200"}
            )
            assert len(rel_path) < 4096, f"aggregate URL reached {len(rel_path)} chars"
            with urlopen(f"{url}{rel_path}") as agg_resp:
                assert agg_resp.status == 200
                agg = json.loads(agg_resp.read())
            assert agg["count"] == 1
            assert [item["id"] for item in agg["items"]] == ["imp-heavy"]

            over_query = urlencode(
                [
                    ("parent", "system"),
                    ("view", "components"),
                    *[("expanded", scope_id) for scope_id in one_over_ids],
                ]
            )
            with pytest.raises(HTTPError) as exc_info:
                urlopen(f"{url}/api/v1/map?{over_query}")
            assert exc_info.value.code == 400
        finally:
            server.shutdown()
            running.result()
