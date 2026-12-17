# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check review signals at the same map boundary that serves Studio and MCP."""

from pathlib import Path

import pytest
from studio_dataset import open_studio, publish, studio
from test_explorer_mcp_workflow import _ToolRegistry

from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query.dispatch import query


def test_discovery_uses_observed_lines_without_a_size_rule(tmp_path: Path) -> None:
    data = _inventory(100, 1, 0)
    data.update(components=[], documents={}, modules=[], file_sizes={}, observed_only=True)
    data["explorer"][0]["files"][0]["physical_lines"] = 17
    data["explorer"][0]["measures"] = [
        {
            "module": "reader",
            "file": "reader.py",
            "calls_total": 7,
            "typing_positions": 3,
            "untyped_private_accesses": 0,
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
    file = query(snapshot, tmp_path, "atlas", {})["modules"][0]
    assert file["physical_lines"] == 17
    assert file["calls_total"] == 7
    assert file["typing_positions"] == 3
    assert file["untyped_private_accesses"] == 0
    module = query(snapshot, tmp_path, "search", {"text": "reader"})["items"][0]
    assert module["physical_lines"]["count"] == 17
    assert module["calls_total"] == file["calls_total"]
    assert module["untyped_private_accesses"] == file["untyped_private_accesses"]


def _inventory(lines: int, targets: int, interfaces: int) -> dict[str, object]:
    return {
        "version": 1,
        "components": [{"id": "io", "name": "IO", "parent": None}],
        "documents": {
            "io/.archkeel.json": {
                "id": "io",
                "provides": [{"id": f"api{i}"} for i in range(interfaces)],
            }
        },
        "modules": [{"name": "reader", "path": "reader.py", "component": "io"}],
        "file_sizes": {"size": {"lines": {"reader.py": lines}, "unreadable": []}},
        "coverage": [{"part": None, "states": {"source": "complete"}}],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "files": [{"module": "reader", "path": "reader.py", "id": "R"}],
                "imports": [
                    {
                        "id": f"site{i}",
                        "source_module": "reader",
                        "target_module": target,
                        "resolution": "external",
                        "inferred_receiver": target == "inferred",
                        "evidence_ids": [],
                    }
                    for i, target in enumerate(
                        [*(f"lib{j}" for j in range(targets)), "lib0", "inferred"]
                    )
                ],
            }
        ],
    }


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
) -> None:
    snapshot = publish(tmp_path, _inventory(size, imports, apis))
    server = _ToolRegistry()
    explorer_mcp._query_tools(server, snapshot, tmp_path)
    page = server.tools["map"](limit=1)
    assert page["items"][0]["declared_interfaces"] == {
        "count": apis,
        "level": api_level,
        "lower_bound": False,
    }
    args = {"parent": "component:io", "view": "contents", "limit": 1}
    module = server.tools["map"](**args)["items"][0]
    assert module == query(snapshot, tmp_path, "map", args)["items"][0]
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
    tmp_path: Path, coverage: dict[str, object]
) -> None:
    data = _inventory(100, 14, 1)
    del data["documents"]
    data["file_sizes"] = {
        "one": {"lines": {"reader.py": 100}, "unreadable": []},
        "two": {"lines": {"reader.py": 800}, "unreadable": []},
    }
    data["coverage"] = [coverage]
    snap = publish(tmp_path, data)
    assert (
        "declared_interfaces"
        not in query(snap, tmp_path, "map", {"parent": "system", "view": "components"})["items"][0]
    )
    args = {"parent": "component:io", "view": "contents"}
    module = query(snap, tmp_path, "map", args)["items"][0]
    assert "physical_lines" not in module
    assert module["import_targets"] == {"count": 14, "lower_bound": True, "level": "unknown"}


def test_unresolved_site_and_wrong_file_identity_do_not_inflate_imports(tmp_path: Path) -> None:
    data = _inventory(100, 14, 1)
    inventory = data["explorer"]
    assert isinstance(inventory, list)
    sites = inventory[0]["imports"]
    sites.extend(
        [
            dict(sites[0], id="unresolved", target_module="other", resolution="unresolved"),
            dict(
                sites[0],
                id="mismatch",
                target_module="extra",
                source_file={"kind": "observed", "id": "X"},
            ),
        ]
    )
    args = {"parent": "component:io", "view": "contents"}
    module = query(publish(tmp_path, data), tmp_path, "map", args)["items"][0]
    assert module["import_targets"] == {"count": 14, "lower_bound": True, "level": "unknown"}


@pytest.mark.usefixtures("studio_assets")
def test_diagram_shows_measured_counts_and_lower_bounds(tmp_path: Path) -> None:
    data = _inventory(501, 30, 5)
    data["coverage"] = []
    with studio(tmp_path, publish(tmp_path, data)) as (page, url):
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


def test_atlas_reuses_map_metrics_and_distinguishes_no_measurement(tmp_path: Path) -> None:
    data = _inventory(100, 30, 0)
    data["coverage"] = []
    snap = publish(tmp_path, data)
    atlas = query(snap, tmp_path, "atlas", {})
    assert atlas["components"][0]["declared_interfaces"] == {
        "count": 0,
        "lower_bound": False,
        "level": "normal",
    }
    module = query(snap, tmp_path, "map", {"parent": "component:io", "view": "contents"})
    assert atlas["modules"][0]["import_targets"] == module["items"][0]["import_targets"]
    assert atlas["modules"][0]["import_targets"]["lower_bound"]
    del data["documents"]
    del data["explorer"]
    empty = query(publish(tmp_path, data, "missing"), tmp_path, "atlas", {})
    assert "declared_interfaces" not in empty["components"][0]
    assert "import_targets" not in empty["modules"][0]


def test_discovery_atlas_groups_by_part_without_claiming_ownership(tmp_path: Path) -> None:
    data = _inventory(501, 30, 5)
    data.update(components=[], documents={}, modules=[], file_sizes={}, observed_only=True)
    data["explorer"][0]["part"] = "service"
    with studio(tmp_path, publish(tmp_path, data, verified=False)) as (page, url):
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
def test_module_currents_keep_internal_records_out_of_neighbours(tmp_path: Path) -> None:
    data = _inventory(0, 0, 0)
    data.update(components=[], documents={}, modules=[], file_sizes={}, observed_only=True)
    part = data["explorer"][0]
    part["files"].append({"module": "writer", "path": "writer.py", "id": "W"})
    part["imports"] = [
        {
            "id": f"site{i}",
            "source_module": "reader",
            "target_module": target,
            "resolution": "local",
            "evidence_ids": [],
        }
        for i, target in enumerate(("reader", "writer", "writer"))
    ]
    with studio(tmp_path, publish(tmp_path, data, verified=False)) as (page, url):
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


def test_atlas_layers_keep_module_and_component_units(tmp_path: Path) -> None:
    data = _inventory(501, 30, 5)
    data["coverage"] = []
    with studio(tmp_path, publish(tmp_path, data)) as (page, url):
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
