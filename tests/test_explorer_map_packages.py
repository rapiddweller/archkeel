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
    mixed = json.dumps(
        {"language": None, "languages": ["python", "rust", "typescript"], "language_unknown": True}
    )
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
