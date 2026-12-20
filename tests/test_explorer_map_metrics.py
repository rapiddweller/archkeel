# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check review signals at the same map boundary that serves Studio and MCP."""

import json
import sqlite3
from pathlib import Path

import pytest
from corpus_support import commit_tree
from studio_dataset import _new_studio_store, open_studio, studio
from test_explorer_atlas import _observed_imports, _observed_modules
from test_explorer_mcp_workflow import _ToolRegistry

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference


def _reader_snapshot(
    root: Path,
    schema: str,
    *,
    module_metrics: dict[str, object],
    component_metrics: dict[str, object] | None = None,
    part: str | None = None,
) -> Path:
    snapshot = root / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, schema, root, verified=component_metrics is not None)
        parent = "system"
        if component_metrics is not None:
            parent = "component:io"
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) "
                "VALUES ('component:io','IO','component','system',?)",
                (json.dumps(component_metrics),),
            )
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'reader.py')")
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference("reader.py", 1),),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,path,language,source_loc_id,body) "
            "VALUES ('module:reader','reader','module',?,?,'reader.py','python',1,?)",
            (parent, part, json.dumps(module_metrics)),
        )
    return snapshot


def test_discovery_uses_observed_lines_without_a_size_rule(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = _reader_snapshot(
        tmp_path,
        native_schema,
        module_metrics={
            "physical_lines": {"count": 17, "level": "normal", "lower_bound": False},
            "calls_total": 7,
            "typing_positions": 3,
            "untyped_private_accesses": 0,
        },
    )
    file = query(snapshot, tmp_path, "atlas", {})["modules"][0]
    assert file["physical_lines"] == 17
    assert file["calls_total"] == 7
    assert file["typing_positions"] == 3
    assert file["untyped_private_accesses"] == 0
    module = query(snapshot, tmp_path, "search", {"text": "reader"})["items"][0]
    assert module["physical_lines"]["count"] == 17
    assert module["calls_total"] == file["calls_total"]
    assert module["untyped_private_accesses"] == file["untyped_private_accesses"]


def _measured_project(root: Path, core: Path, size: int, imports: int, apis: int) -> Path:
    project = root / "project"
    package = project / "io"
    package.mkdir(parents=True)
    (project / "archkeel.toml").write_text(
        "[scan]\nlanguage='python'\nroots=['io']\nnamespace='io'\n"
    )
    (project / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "sample",
                "responsibilities": ["Own the project."],
            }
        )
    )
    (package / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "io",
                "responsibilities": ["Read input."],
                "provides": [
                    {
                        "id": f"api{i}",
                        "operations": [{"name": f"read_{i}", "binding": f"io.reader:read_{i}"}],
                    }
                    for i in range(apis)
                ],
            }
        )
    )
    lines = [f"import external_package_{i}" for i in range(imports)]
    lines.append("import external_package_0")
    lines.extend(f"def read_{i}(): pass" for i in range(apis))
    lines.extend("# line" for _ in range(size - len(lines)))
    (package / "reader.py").write_text("\n".join(lines) + "\n")
    commit_tree(project)
    return current_store(
        ProjectRoot.of(project, None), core, discovery=False, cache=root / "cache"
    ).base_path


@pytest.mark.parametrize(
    ("size", "imports", "apis", "size_level", "import_level", "api_level"),
    [
        (300, 14, 4, "normal", "normal", "normal"),
        (301, 15, 5, "warning", "warning", "warning"),
        (500, 29, 9, "warning", "warning", "warning"),
        (501, 30, 10, "high", "critical", "critical"),
        (1000, 14, 10, "high", "normal", "critical"),
        (1001, 15, 4, "critical", "warning", "normal"),
    ],
)
def test_map_hints_are_independent_of_page_size(
    tmp_path: Path,
    size: int,
    imports: int,
    apis: int,
    size_level: str,
    import_level: str,
    api_level: str,
    release_core: Path,
) -> None:
    snapshot = _measured_project(tmp_path, release_core, size, imports, apis)
    root = tmp_path / "project"
    server = _ToolRegistry()
    explorer_mcp._query_tools(server, snapshot, root)
    page = server.tools["map"](limit=1)
    assert page["items"][0]["declared_interfaces"] == {
        "count": apis,
        "level": api_level,
        "lower_bound": False,
    }
    args = {"parent": "component:io", "view": "contents", "limit": 1}
    module = server.tools["map"](**args)["items"][0]
    assert module == query(snapshot, root, "map", args)["items"][0]
    assert module["import_targets"] == {
        "count": imports,
        "level": import_level,
        "lower_bound": False,
    }
    assert module["physical_lines"] == {"count": size, "level": size_level, "lower_bound": False}


@pytest.mark.parametrize(
    "coverage", [{"part": None, "states": {"source": "partial"}}, {"part": None}]
)
def test_incomplete_measurements_never_imply_a_small_file_or_api(
    tmp_path: Path, coverage: dict[str, object], native_schema: str
) -> None:
    snap = _reader_snapshot(
        tmp_path,
        native_schema,
        component_metrics={},
        module_metrics={"import_targets": {"count": 14, "lower_bound": True, "level": "unknown"}},
    )
    with sqlite3.connect(snap) as db:
        states = coverage.get("states")
        source = states.get("source") if isinstance(states, dict) else None
        db.execute("INSERT INTO coverage_part(part,state_source) VALUES ('',?)", (source,))
    assert (
        "declared_interfaces"
        not in query(snap, tmp_path, "map", {"parent": "system", "view": "components"})["items"][0]
    )
    args = {"parent": "component:io", "view": "contents"}
    module = query(snap, tmp_path, "map", args)["items"][0]
    assert "physical_lines" not in module
    assert module["import_targets"] == {"count": 14, "lower_bound": True, "level": "unknown"}


def test_unresolved_site_and_wrong_file_identity_do_not_inflate_imports(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _reader_snapshot(
        tmp_path,
        native_schema,
        component_metrics={},
        module_metrics={"import_targets": {"count": 14, "lower_bound": True, "level": "unknown"}},
    )
    with sqlite3.connect(snap) as db:
        db.executemany(
            "INSERT INTO relation(id,source,kind,resolution,target_name,body) "
            "VALUES (?,?,'import_site',?,?,?)",
            [
                ("unresolved", "module:reader", "unresolved", "other", "{}"),
                (
                    "mismatch",
                    "unowned:reader",
                    "external",
                    "extra",
                    '{"source_file":{"kind":"observed","id":"X"}}',
                ),
            ],
        )
    args = {"parent": "component:io", "view": "contents"}
    module = query(snap, tmp_path, "map", args)["items"][0]
    assert module["import_targets"] == {"count": 14, "lower_bound": True, "level": "unknown"}


def _review_snapshot(tmp_path: Path, native_schema: str) -> Path:
    return _reader_snapshot(
        tmp_path,
        native_schema,
        module_metrics={
            "physical_lines": {"count": 501, "level": "high", "lower_bound": False},
            "import_targets": {"count": 30, "level": "critical", "lower_bound": True},
        },
        component_metrics={
            "declared_interfaces": {"count": 5, "level": "warning", "lower_bound": False}
        },
    )


@pytest.mark.usefixtures("studio_assets")
def test_diagram_shows_measured_counts_and_lower_bounds(tmp_path: Path, native_schema: str) -> None:
    with studio(tmp_path, _review_snapshot(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        page.wait(
            "document.querySelector('.ak-measures [data-level=warning]')?.textContent"
            " === '5 interfaces'"
        )
        page.evaluate(
            "document.querySelector('[data-id=\"component:io\"] .ak-wb-card-button').focus()"
        )
        page.press("Enter")
        page.wait(
            "document.querySelector('.ak-measures [data-level=high]')?.textContent === '501 lines'"
        )
        page.wait(
            "document.querySelector('.ak-measures [data-level=critical]')?.textContent"
            " === '≥30 import targets'"
        )


def test_atlas_reuses_map_metrics_and_distinguishes_no_measurement(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _reader_snapshot(
        tmp_path,
        native_schema,
        module_metrics={"import_targets": {"count": 30, "level": "critical", "lower_bound": True}},
        component_metrics={
            "declared_interfaces": {"count": 0, "level": "normal", "lower_bound": False}
        },
    )
    atlas = query(snap, tmp_path, "atlas", {})
    assert atlas["components"][0]["declared_interfaces"] == {
        "count": 0,
        "lower_bound": False,
        "level": "normal",
    }
    module = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    assert atlas["modules"][0]["import_targets"] == module["items"][0]["import_targets"]
    assert atlas["modules"][0]["import_targets"]["lower_bound"]
    missing = tmp_path / "missing"
    missing.mkdir()
    empty = query(
        _reader_snapshot(missing, native_schema, module_metrics={}, component_metrics={}),
        missing,
        "atlas",
        {},
    )
    assert "declared_interfaces" not in empty["components"][0]
    assert "import_targets" not in empty["modules"][0]


def test_discovery_atlas_groups_by_part_without_claiming_ownership(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _reader_snapshot(
        tmp_path,
        native_schema,
        part="service",
        module_metrics={"import_targets": {"count": 30, "level": "critical", "lower_bound": True}},
    )
    with studio(tmp_path, snap) as (page, url):
        open_studio(page, url)
        page.evaluate(
            "[...document.querySelectorAll('button')].find(b => b.innerText==='Atlas').click()"
        )
        page.wait("document.querySelector('.atlas aside')?.innerText.includes('Part · service')")
        text = page.evaluate("document.querySelector('.atlas aside').innerText")
        assert "owned module" not in text and "Size unmeasured" in text
        assert "30 import targets" in text
        for mode in ("Skyline", "Strata"):
            page.evaluate(
                "[...document.querySelectorAll('.atlas button')]"
                f".find(b => b.innerText==='{mode}').click()"
            )
            page.wait("document.querySelector('.atlas-stage canvas') !== null")
            legend = page.evaluate("document.querySelector('.atlas footer').innerText")
            assert "distinct import targets" in legend and "lower bound" in legend
            assert "physical lines" not in legend


@pytest.mark.usefixtures("studio_assets")
def test_module_currents_keep_internal_records_out_of_neighbours(
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        _observed_modules(
            db,
            [
                ("module:reader", "reader", "reader.py", False),
                ("module:writer", "writer", "writer.py", False),
            ],
            "python",
        )
        _observed_imports(db, [("reader", "reader"), ("reader", "writer"), ("reader", "writer")])
    with studio(tmp_path, snap) as (page, url):
        open_studio(page, url)
        button = "[...document.querySelectorAll('button')].find(b => b.innerText==="
        page.evaluate(f"{button}'Atlas').click()")
        page.wait(f"!!{button}'Currents')")
        page.wait(f"!!{button}'Module focus')")
        page.evaluate(f"{button}'Module focus').click()")
        page.wait(
            "document.querySelector('.atlas aside')?.innerText.includes('within this module: 1')"
        )
        links = """document.querySelectorAll('.atlas svg g[role="button"]')"""
        assert page.evaluate(f"{links}.length") == 1
        assert (
            page.evaluate(f"{links}[0].getAttribute('aria-label')")
            == "writer.py · 2 import records"
        )
        page.evaluate(f"{links}[0].dispatchEvent(new MouseEvent('click', {{bubbles:true}}))")
        page.wait("document.querySelector('.atlas aside code')?.innerText === 'writer.py'")
        page.evaluate(f"{button}'Fingerprint').click()")
        page.wait("document.querySelector('.fingerprint') !== null")
        assert page.evaluate("document.querySelector('.atlas aside code').innerText") == "writer.py"


def test_atlas_layers_keep_module_and_component_units(tmp_path: Path, native_schema: str) -> None:
    with studio(tmp_path, _review_snapshot(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        for label in ("Atlas", "Fingerprint", "Coupling", "API surface"):
            button = (
                f"[...document.querySelectorAll('button')].find(b => b.innerText === '{label}')"
            )
            page.wait(button + " !== undefined", timeout=5)
            page.evaluate(button + ".click()")
        page.wait(
            "document.querySelector('.atlas aside')?.innerText.includes('≥30 import targets')"
        )
        page.wait(
            "document.querySelector('.atlas aside')?.innerText.includes('5 declared interfaces')"
        )
        assert "Review hints" in page.evaluate("document.querySelector('.atlas footer').innerText")
