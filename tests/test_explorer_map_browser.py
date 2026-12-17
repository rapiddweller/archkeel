# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the progressive map through the localhost browser entry point."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_static_import_remains_reachable_from_a_tile(tmp_path: Path) -> None:
    (tmp_path / "a.rs").write_text("use b;\n")
    (tmp_path / "b.rs").write_text("")
    snapshot = tmp_path / "static.sqlite"
    topology = {
        "version": 1,
        "complete": False,
        "components": [
            {"id": "a", "name": "A", "parent": None},
            {"id": "b", "name": "B", "parent": None},
        ],
        "modules": [
            {"name": "app.a", "path": "a.rs", "component": "a"},
            {"name": "app.b", "path": "b.rs", "component": "b"},
        ],
        "edges": [],
        "locations": {"E1": {"path": "a.rs", "line": 1}},
        "explorer": [
            {
                "language": "rust",
                "imports": [
                    {
                        "id": "I1",
                        "source_module": "app.a",
                        "target_module": "app.b",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": ["E1"],
                    }
                ],
            }
        ],
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 1')"
                )
                inspector = "document.querySelector('.inspector')"
                warning = "Unknown: Coverage is incomplete or not published."
                assert page.evaluate(f"{inspector}.textContent").count(warning) == 1
                page.evaluate(
                    f"[...{inspector}.querySelectorAll('summary')]"
                    ".find(s => s.textContent.startsWith('Observed imports')).click()"
                )
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-connections > summary')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                relation = (
                    "[...document.querySelectorAll('.inspector-relation > summary')]"
                    ".find(row => row.textContent.includes('app.a'))"
                )
                page.wait(relation + " !== undefined")
                page.evaluate(relation + ".click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a.rs:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_overlapping_import_origins_keep_separate_evidence(tmp_path: Path) -> None:
    (tmp_path / "a.rs").write_text("use b;\n")
    (tmp_path / "b.rs").write_text("")
    snapshot = tmp_path / "overlap.sqlite"
    topology = {
        "version": 1,
        "complete": False,
        "components": [
            {"id": "a", "name": "A", "parent": None},
            {"id": "b", "name": "B", "parent": None},
        ],
        "modules": [
            {"name": "app.a", "path": "a.rs", "component": "a"},
            {"name": "app.b", "path": "b.rs", "component": "b"},
        ],
        "edges": [
            {
                "id": "model",
                "source": "app.a",
                "target": "app.b",
                "resolution": "resolved",
                "count": 1,
                "facts": [{"id": "SITE-1"}],
                "evidence": [{"path": "a.rs", "line": 1, "evidence_id": "M1"}],
            }
        ],
        "locations": {"E1": {"path": "a.rs", "line": 1}, "E2": {"path": "a.rs", "line": 1}},
        "explorer": [
            {
                "language": "rust",
                "imports": [
                    {
                        "id": name,
                        "source_module": "app.a",
                        "target_module": "app.b",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": [evidence],
                    }
                    for name, evidence in [("I1", "E1"), ("I2", "E2")]
                ],
            }
        ],
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 2')"
                )
                assert page.evaluate(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('Outgoing Import × 1')"
                )
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-connections > summary')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                relations = (
                    "[...document.querySelectorAll('.inspector-relation > summary')]"
                    ".filter(row => row.textContent.includes('app.a'))"
                )
                page.wait(relations + ".length === 2")
                page.evaluate(relations + "[0].click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a.rs:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.parametrize(("width", "height"), [(1440, 900), (3440, 1440)])
def test_map_keeps_ports_and_keyboard_navigation_available(
    tmp_path: Path, width: int, height: int
) -> None:
    snapshot = tmp_path / "cache" / "sample.sqlite"
    topology = {
        "version": 1,
        "components": [
            {"id": "entry", "name": "Entry", "parent": None, "public": ["app.entry.start"]},
            {"id": "data", "name": "Data", "parent": None},
        ],
        "modules": [
            {"name": f"app.entry.{i}", "component": "entry", "path": f"entry{i}.py"}
            for i in range(40)
        ],
        "edges": [],
        "component_edges": [
            {"id": "entry:import", "source": "entry", "target": "data", "resolution": "resolved"}
        ],
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": "run",
                        "module": "app.entry.0",
                        "kind": "function",
                        "qualified_name": "app.entry.0.run",
                        "evidence_ids": [],
                    }
                ],
            }
        ],
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=width, height=height) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelectorAll('.ak-wb-card').length === 2")
                assert page.evaluate("document.querySelectorAll('.ak-wb-card').length") == 2
                entry = "document.querySelector('[data-id=\"component:entry\"] .ak-wb-card-button')"
                assert "1 observed pub" in page.evaluate(entry + ".textContent")
                assert "app.entry.start" not in page.evaluate(entry + ".textContent")
                page.select_map_card(entry)
                page.wait(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('app.entry.start')"
                )
                page.evaluate(entry + ".focus()")
                page.press("Enter")
                page.wait("document.querySelectorAll('.ak-file-nav button').length === 40")
                page.wait("document.querySelector('.ak-focus-card') !== null")
                assert (
                    page.evaluate("document.querySelectorAll('.react-flow__node-card').length") <= 4
                )
                assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 0
                page.show_module_cards()
                page.wait("document.querySelectorAll('.ak-inventory-item').length === 40")
                row = """document.querySelector('li[data-id="module:app.entry.0"]')"""
                module = row + ".querySelector('.ak-inventory-item')"
                page.evaluate(module + ".focus()")
                page.press(" ")
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'app.entry.0'"
                )
                assert "entry0.py" in page.evaluate(
                    "document.querySelector('#selection-details').innerText"
                )
                assert page.evaluate(module + ".getAttribute('aria-pressed')") == "true"
                # A selected module does not move the scope: the breadcrumb stays on the entry.
                assert (
                    page.evaluate(
                        "document.querySelector('#scope-breadcrumbs [aria-current]').textContent"
                    )
                    == "Entry"
                )
                page.evaluate(row + ".querySelector('.ak-inventory-open').focus()")
                page.press("Enter")
                page.wait("document.querySelector('.ak-wb-card [aria-label$=function]') !== null")
                assert "run" in page.evaluate(
                    "document.querySelector('.studio-whiteboard').innerText"
                )
                page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
                page.wait(entry + " !== null")
                assert page.evaluate(row + " === null")
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_group_connections_open_all_relations_and_evidence(tmp_path: Path) -> None:
    snapshot = tmp_path / "cache" / "relations.sqlite"
    topology = {
        "version": 1,
        "components": [
            {"id": "a", "name": "A", "parent": None},
            {"id": "b", "name": "B", "parent": None},
        ],
        "modules": [
            {"name": "a.one", "path": "a/one.py", "component": "a"},
            {"name": "a.two", "path": "a/two.py", "component": "a"},
            {"name": "b.one", "path": "b/one.py", "component": "b"},
        ],
        "edges": [
            {
                "id": "first",
                "source": "a.one",
                "target": "b.one",
                "resolution": "resolved",
                "count": 1,
            },
            {
                "id": "second",
                "source": "a.two",
                "target": "b.one",
                "resolution": "resolved",
                "count": 1,
            },
        ],
        "explorer": [
            {
                "language": "python",
                "imports": [
                    {
                        "id": "static-first",
                        "source_module": "a.one",
                        "target_module": "b.one",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": ["E1"],
                    }
                ],
            }
        ],
        "locations": {"E1": {"path": "a/one.py", "line": 1}},
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import × 2')"
                )
                groups = "[...document.querySelectorAll('.inspector-connections > summary')]"
                regular = groups + ".find(row => row.textContent.includes('Outgoing Import × 2'))"
                static_title = "Outgoing Import · observed, static"
                static = groups + f".find(row => row.textContent.startsWith('{static_title}'))"
                relation_rows = ".parentElement.querySelectorAll('.inspector-relation > summary')"
                page.evaluate(regular + ".click()")
                relations = regular + relation_rows
                page.wait(relations + ".length === 2")
                assert page.evaluate(
                    f"Array.from({relations}).every(row => row.textContent.includes('b.one'))"
                )
                assert page.evaluate(relations + "[0].querySelector('wbr') !== null")
                text = page.evaluate("document.getElementById('selection-details').textContent")
                assert "a.one" in text and "a.two" in text
                page.evaluate(relations + "[0].click()")
                page.wait(
                    "document.getElementById('selection-details').textContent"
                    ".includes('Dependency evidence')"
                )
                assert "no indexed source location" in page.evaluate(
                    "document.getElementById('selection-details').textContent"
                )
                page.evaluate(static + ".click()")
                static_relations = static + relation_rows
                page.wait(static_relations + ".length > 0")
                assert "b.one" in page.evaluate(static_relations + "[0].textContent")
                page.evaluate(static_relations + "[0].click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a/one.py:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_component_scope_shows_direct_modules_and_keeps_evidence(tmp_path: Path) -> None:
    snapshot = tmp_path / "cache" / "groups.sqlite"
    topology = {
        "version": 1,
        "observed_only": True,
        "components": [{"id": "a", "name": "A", "parent": None}],
        "modules": [
            {"name": "a.first.one", "path": "a/first/one.py", "component": "a"},
            {"name": "a.first.two", "path": "a/first/two.py", "component": "a"},
            {"name": "a.second.one", "path": "a/second/one.py", "component": "a"},
            *[
                {"name": f"a.second.extra{i}", "path": f"a/second/extra{i}.py", "component": "a"}
                for i in range(12)
            ],
        ],
        "edges": [
            {
                "id": "one",
                "source": "a.first.one",
                "target": "a.second.one",
                "resolution": "resolved",
            },
            {
                "id": "two",
                "source": "a.first.two",
                "target": "a.second.one",
                "resolution": "resolved",
            },
        ],
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                group = """document.querySelector('.react-flow__node[data-id="component:a"]')"""
                page.wait(group + " !== null")
                assert (
                    page.evaluate(
                        'document.querySelector(\'[data-id="component:a"] '
                        ".ak-wb-stereotype').textContent"
                    )
                    == "Package group · language unknown"
                )
                assert "Package group" in page.evaluate(
                    "document.querySelector('.studio-whiteboard').textContent"
                )
                # React Flow fits the view after the first layout, so the node moves for a short
                # time. Click only after its rectangle has stayed the same for 12 frames.
                box = page.wait("""(async () => {
                    const button = document.querySelector('[data-id="component:a"] button');
                    const read = () => JSON.stringify(button.getBoundingClientRect());
                    let last = read();
                    for (let still = 0; still < 12;) {
                        await new Promise(requestAnimationFrame);
                        const now = read();
                        still = now === last ? still + 1 : 0;
                        last = now;
                    }
                    const r = button.getBoundingClientRect();
                    const x = r.x + r.width / 2;
                    const y = r.y + r.height / 2;
                    return button.contains(document.elementFromPoint(x, y)) && {x, y};
                })()""")
                for count in (1, 2):
                    for kind in ("mousePressed", "mouseReleased"):
                        page.send(
                            "Input.dispatchMouseEvent",
                            type=kind,
                            button="left",
                            clickCount=count,
                            **box,
                        )
                page.wait("document.querySelectorAll('.ak-file-nav button').length === 15")
                page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
                page.evaluate("document.querySelector('.react-flow__controls-fitview').click()")
                assert page.evaluate(
                    "new DOMMatrix(getComputedStyle(document.querySelector("
                    "'.react-flow__viewport')).transform).a >= 0.8"
                )
                page.evaluate("""document.querySelector('[title="a/second/extra0.py"]').click()""")
                page.wait(
                    "document.querySelector('.ak-focus-card')?.innerText.includes('extra0.py')"
                )
                assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 0
                page.show_module_cards()
                page.wait("document.querySelectorAll('.ak-package-boundary').length === 2")
                assert page.evaluate("document.querySelectorAll('.ak-inventory-item').length") == 15
                page.evaluate("document.querySelector('.ak-scope-views button').click()")
                module = (
                    """document.querySelector('[data-id="module:a.first.one"].react-flow__node')"""
                )
                page.wait(module + " !== null")
                count = page.evaluate("document.querySelectorAll('.react-flow__node-card').length")
                assert count == 3
                assert page.evaluate(
                    "document.querySelectorAll('.react-flow__node-scopeGroup').length === 2"
                )
                page.select_map_card(module)
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'a.first.one'"
                )
                assert page.evaluate(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('Observed imports')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)
