# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression tests for component call rollup (#2533) and collapsed Python packages (P1-1)."""

from __future__ import annotations

from pathlib import Path

import pytest

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity
from store_fixture import populate, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


def _write_py(root: Path, rel: str, body: str = "def f():\n    return 1\n") -> None:
    file = root / rel
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(body, encoding="utf-8")


def test_component_calls_roll_up_from_explorer_part_module_twins(tmp_path: Path) -> None:
    for rel in ("src/shell/a.py", "src/shell/b.py", "src/frame/c.py"):
        _write_py(tmp_path, rel)
    topology = {
        "version": 1,
        "system_parts": [{"id": "shell", "title": "Shell"}],
        "components": [
            {"id": "top", "name": "Top", "parent": None, "part": "shell"},
            {"id": "cli", "name": "CLI", "parent": "top", "part": "shell"},
            {"id": "api", "name": "API", "parent": "top", "part": "shell"},
            {"id": "store", "name": "Store", "parent": None, "part": "shell"},
        ],
        "modules": [
            {"name": "shell.a", "path": "src/shell/a.py", "component": "cli", "part": "shell"},
            {"name": "shell.b", "path": "src/shell/b.py", "component": "api", "part": "shell"},
            {"name": "frame.c", "path": "src/frame/c.py", "component": "store", "part": "shell"},
        ],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "part": "shell",
                "symbols": [
                    {
                        "id": "fn_a",
                        "kind": "function",
                        "module": "shell.a",
                        "qualified_name": "shell.a.run",
                        "evidence_ids": [],
                    },
                    {
                        "id": "fn_b",
                        "kind": "function",
                        "module": "shell.b",
                        "qualified_name": "shell.b.handle",
                        "evidence_ids": [],
                    },
                    {
                        "id": "fn_c",
                        "kind": "function",
                        "module": "frame.c",
                        "qualified_name": "frame.c.save",
                        "evidence_ids": [],
                    },
                ],
                "calls": [
                    {
                        "id": "call-internal",
                        "source_definition_id": "fn_a",
                        "source_module": "shell.a",
                        "target_definition_id": "fn_b",
                        "expression": "handle()",
                        "targets": ["shell.b.handle"],
                        "status": "resolved",
                        "candidates_truncated": False,
                        "evidence_ids": [],
                    },
                    {
                        "id": "call-cross",
                        "source_definition_id": "fn_a",
                        "source_module": "shell.a",
                        "target_definition_id": "fn_c",
                        "expression": "save()",
                        "targets": ["frame.c.save"],
                        "status": "resolved",
                        "candidates_truncated": False,
                        "evidence_ids": [],
                    },
                ],
            }
        ],
    }
    snap = tmp_path / "calls.sqlite"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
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


def test_dense_python_component_collapses_packages_with_breadcrumbs(tmp_path: Path) -> None:
    pkgs = ("clients", "data_sources", "exporters", "util")
    modules = []
    symbols = []
    calls = []
    for pkg in pkgs:
        for idx in range(6):
            rel = f"src/io/{pkg}/mod_{idx}.py"
            _write_py(tmp_path, rel)
            mod_name = f"io.{pkg}.mod_{idx}"
            modules.append({"name": mod_name, "path": rel, "component": "io"})
            symbols.append(
                {
                    "id": f"fn_{pkg}_{idx}",
                    "kind": "function",
                    "module": mod_name,
                    "qualified_name": f"{mod_name}.run",
                    "evidence_ids": [],
                }
            )
    _write_py(tmp_path, "src/io/facade.py")
    modules.append({"name": "io.facade", "path": "src/io/facade.py", "component": "io"})
    calls.append(
        {
            "id": "call-pkg",
            "source_definition_id": "fn_clients_0",
            "source_module": "io.clients.mod_0",
            "target_definition_id": "fn_exporters_0",
            "expression": "export()",
            "targets": ["io.exporters.mod_0.run"],
            "status": "resolved",
            "candidates_truncated": False,
            "evidence_ids": [],
        }
    )
    topology = {
        "version": 1,
        "components": [{"id": "io", "name": "IO", "parent": None}],
        "modules": modules,
        "edges": [
            {
                "id": "imp-1",
                "source": "io.clients.mod_0",
                "target": "io.exporters.mod_0",
                "resolution": "resolved",
            }
        ],
        "explorer": [{"language": "python", "symbols": symbols, "calls": calls}],
    }
    snap = tmp_path / "packages.sqlite"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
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


def test_small_component_stays_flat_without_forced_collapse(tmp_path: Path) -> None:
    modules = []
    for pkg in ("clients", "exporters"):
        rel = f"src/io/{pkg}/one.py"
        _write_py(tmp_path, rel)
        modules.append({"name": f"io.{pkg}.one", "path": rel, "component": "io"})
    topology = {
        "version": 1,
        "components": [{"id": "io", "name": "IO", "parent": None}],
        "modules": modules,
        "edges": [],
    }
    snap = tmp_path / "small.sqlite"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    page = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    assert page["view"] == "contents"
    assert [item["kind"] for item in page["items"]] == ["module", "module"]


@pytest.mark.parametrize("extension", ["py", "ts", "rs"])
def test_small_contents_group_direct_modules_without_moving_components(
    tmp_path: Path, extension: str
) -> None:
    from studio_dataset import publish

    modules = []
    for folder in ("reader", "writer"):
        path = f"src/{folder}/index.{extension}"
        _write_py(tmp_path, path, "")
        modules.append({"name": f"{folder}.index", "path": path, "component": "io"})
    data = {
        "version": 1,
        "components": [
            {"id": "io", "name": "IO", "parent": None},
            {"id": "api", "name": "API", "parent": "io"},
        ],
        "modules": modules,
        "edges": [],
    }
    snapshot = publish(tmp_path, data)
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


def test_component_language_summary_keeps_mixed_and_unknown_descendants(tmp_path: Path) -> None:
    from studio_dataset import publish

    data = {
        "version": 1,
        "components": [
            {"id": "root", "name": "Root", "parent": None},
            {"id": "child", "name": "Child", "parent": "root"},
            {"id": "leaf", "name": "Leaf", "parent": "child"},
        ],
        "modules": [
            {"name": "a", "path": "a", "component": "root", "language": "python"},
            {"name": "b", "path": "b", "component": "child", "language": "typescript"},
            {"name": "c", "path": "c", "component": "leaf", "language": "rust"},
            {"name": "d", "path": "d.rs", "component": "leaf"},
        ],
        "edges": [],
    }
    page = query(
        publish(tmp_path, data), tmp_path, "map", {"parent": "system", "view": "components"}
    )
    (root,) = page["items"]
    assert root["module_count"] == 4
    assert root["languages"] == ["python", "rust", "typescript"]
    assert root["language_unknown"] and root["language"] is None
