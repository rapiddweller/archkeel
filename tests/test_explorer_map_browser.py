# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the progressive map through the localhost browser entry point."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser

from archkeel import explorer_map
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import populate
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot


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
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
                page.evaluate("document.querySelector('[data-element=\"component:a\"]').click()")
                page.wait(
                    "document.querySelector('#details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 1')"
                )
                page.evaluate(
                    "[...document.querySelectorAll('#details button')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                page.wait("document.querySelectorAll('#details .detail-btn').length > 0")
                page.evaluate("document.querySelector('#details .detail-btn').click()")
                page.wait("document.querySelector('#details')?.textContent.includes('a.rs:1')")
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
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
                page.evaluate("document.querySelector('[data-element=\"component:a\"]').click()")
                page.wait(
                    "document.querySelector('#details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 2')"
                )
                assert page.evaluate(
                    "document.querySelector('#details').textContent.includes('Outgoing Import × 1')"
                )
                page.evaluate(
                    "[...document.querySelectorAll('#details button')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                page.wait("document.querySelectorAll('#details .detail-btn').length === 2")
                page.evaluate("document.querySelector('#details .detail-btn').click()")
                page.wait("document.querySelector('#details')?.textContent.includes('a.rs:1')")
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_map_waits_for_all_pages_and_retries_without_committing_stale_scopes(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    projected = []
    project = explorer_map._map_project

    def count_projection(db, parent, view, focus, stored=None, pages=None):
        projected.append(parent)
        return project(db, parent, view, focus, stored, pages)

    monkeypatch.setattr(explorer_map, "_map_project", count_projection)
    snapshot = tmp_path / "paged.sqlite"
    topology = {
        "version": 1,
        "components": [{"id": name, "name": name, "parent": None} for name in ("A", "B")],
        "modules": [{"name": name, "component": "A", "path": name + ".rs"} for name in ("a", "b")],
        "edges": [],
    }
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send(
                    "Page.addScriptToEvaluateOnNewDocument",
                    source="""(() => {
                    const fetchPage = window.fetch;
                    window.fetch = async (input, ...options) => {
                        const url = new URL(input, location.href);
                        if (url.pathname !== '/api/v1/map'
                            || url.searchParams.get('parent') !== 'component:A') {
                            return fetchPage(input, ...options);
                        }
                        const requestedCursor = url.searchParams.get('cursor');
                        const requestedOffset = requestedCursor
                            ? Number(requestedCursor.split(':').at(-1)) : 0;
                        if (requestedCursor) {
                            url.searchParams.set('cursor', requestedCursor.replace(/:\\d+$/, ':' + requestedOffset / 200));
                        }
                        url.searchParams.set('limit', '1');
                        if (url.searchParams.has('cursor')) {
                            if (window.holdPage) {
                                await new Promise(resolve => { window.releasePage = resolve; });
                            }
                            if (window.failPage) throw new Error('Second page did not load.');
                        }
                        const response = await fetchPage(url, ...options);
                        if (window.changeSnapshot && requestedCursor) {
                            const page = await response.json();
                            page.snapshot += '-changed';
                            return new Response(JSON.stringify(page), {
                                headers: {'Content-Type': 'application/json'}
                            });
                        }
                        const page = await response.json();
                        if (page.next_cursor !== null) {
                            page.next_cursor = page.next_cursor.replace(/:\\d+$/, ':' + (requestedOffset + 200));
                        }
                        return new Response(JSON.stringify(page), {
                            headers: {'Content-Type': 'application/json'}
                        });
                    };
                })()""",
                )
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                ready = "document.getElementById('notice').dataset.scopeState"
                open_a = """document.querySelector('[data-element="component:A"]')
                    .dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"""
                page.wait(ready + " === 'complete'")
                page.evaluate("window.holdPage = true")
                page.evaluate(open_a)
                page.wait("typeof window.releasePage === 'function'")
                assert page.evaluate(ready) == "loading"
                assert page.evaluate(
                    "document.querySelector('[data-element=\"module:a\"]') === null"
                )
                page.evaluate("document.getElementById('map').click()")
                page.wait(ready + " === 'complete'")
                page.evaluate(
                    "window.releasePage(); window.holdPage = false; window.failPage = true"
                )
                page.evaluate(open_a)
                page.wait(ready + " === 'partial'")
                assert "Partial scope: A" in page.evaluate(
                    "document.getElementById('notice').textContent"
                )
                page.evaluate(
                    "window.failPage = false; document.querySelector('#notice button').click()"
                )
                page.wait(ready + " === 'complete'")
                assert page.evaluate("""[...document.querySelectorAll('.map-plane .uml-card')]
                    .map(card => card.dataset.element).sort()""") == ["module:a", "module:b"]
                assert page.evaluate("document.getElementById('more').hidden")
                assert projected.count("component:A") == 1
                page.evaluate("document.getElementById('map').click()")
                page.wait(ready + " === 'complete'")
                page.evaluate(open_a)
                page.wait(ready + " === 'complete'")
                assert projected.count("component:A") == 2
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(ready + " === 'complete'")
                page.evaluate("window.changeSnapshot = true")
                page.evaluate(open_a)
                page.wait(ready + " === 'partial'")
                assert "same snapshot and scope" in page.evaluate(
                    "document.getElementById('notice').textContent"
                )
                page.evaluate(
                    "window.changeSnapshot = false; document.querySelector('#notice button').click()"
                )
                page.wait(ready + " === 'complete'")
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.parametrize(("width", "height"), [(1440, 900), (3440, 1440)])
def test_map_keeps_ports_and_tree_navigation_available(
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
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=width, height=height) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('.map-plane [data-element]') !== null")
                assert page.evaluate("document.getElementById('map-modes').hidden")
                assert (
                    page.evaluate(
                        "document.querySelector('.map-plane .map-port-group').textContent"
                    )
                    == "1 public"
                )
                assert page.evaluate(
                    "!document.querySelector('.map-plane').textContent.includes('app.entry.start')"
                )
                assert (
                    page.evaluate("document.querySelectorAll('.map-plane .uml-card').length") == 2
                )
                page.evaluate("document.querySelector('.map-port-group').click()")
                page.wait(
                    "document.querySelector('#details').textContent.includes('app.entry.start')"
                )
                entry = (
                    "document.querySelector('#structure-tree [data-tree-node=\"component:entry\"]')"
                )
                direction = ".dispatchEvent(new KeyboardEvent('keydown',{key:%r,bubbles:true}))"
                page.evaluate(entry + direction % "ArrowRight")
                groups = "document.querySelectorAll('#structure-tree .type-file_group').length"
                page.wait(groups + " === 2")
                page.evaluate(
                    "document.querySelector('#structure-tree .type-file_group')"
                    ".closest('.tree-row').querySelector('.tree-disclosure').click()"
                )
                modules = "document.querySelectorAll('#structure-tree .type-module').length"
                page.wait(modules + " === 36")
                module = (
                    "document.querySelector(`#structure-tree "
                    '[data-tree-node="module:app.entry.0"]`)'
                )
                assert page.evaluate(module + ".title") == "entry0.py"
                hint = page.evaluate(module + ".getAttribute('aria-describedby')")
                assert page.evaluate(f"document.getElementById({hint!r}).textContent") == (
                    "Module · Source entry0.py"
                )
                page.evaluate(module + ".closest('li').querySelector('.tree-disclosure').click()")
                page.wait("document.querySelector('#structure-tree .type-function') !== null")
                assert page.evaluate(
                    "document.querySelector('#structure-tree .type-function').closest('.tree-row')"
                    ".querySelector('.tree-leaf-dot') !== null"
                )
                page.evaluate(module + ".click()")
                page.wait("document.querySelector('#details h2')?.textContent === 'app.entry.0'")
                assert page.evaluate(module + ".getAttribute('aria-pressed')") == "true"
                context = (
                    'document.querySelector(\'.map-plane [data-element="component:entry"]'
                    ".map-context')"
                )
                assert page.evaluate(context + " !== null")
                assert (
                    page.evaluate("document.getElementById('breadcrumbs').textContent.trim()")
                    == "System"
                )
                page.evaluate(entry + direction % "ArrowLeft")
                assert page.evaluate(module + ".getClientRects().length") == 0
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
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('[data-element=\"component:a\"]') !== null")
                page.evaluate("document.querySelector('[data-element=\"component:a\"]').click()")
                page.wait(
                    "document.querySelector('#details')?.textContent"
                    ".includes('Outgoing Import × 2')"
                )
                page.evaluate(
                    "[...document.querySelectorAll('#details button')]"
                    ".find(b => b.textContent.includes('Outgoing Import × 2')).click()"
                )
                page.wait("document.querySelectorAll('#details .detail-btn').length === 2")
                assert page.evaluate("document.querySelector('#details .detail-btn wbr') !== null")
                assert "a.one" in page.evaluate("document.getElementById('details').textContent")
                assert "a.two" in page.evaluate("document.getElementById('details').textContent")
                page.evaluate("document.querySelector('#details .detail-btn').click()")
                page.wait(
                    "document.getElementById('details').textContent.includes('Dependency evidence')"
                )
                assert "no indexed source location" in page.evaluate(
                    "document.getElementById('details').textContent"
                )
                page.evaluate("document.querySelector('[data-element=\"component:a\"]').click()")
                page.evaluate(
                    "[...document.querySelectorAll('#details .detail-btn')]"
                    ".find(b => b.textContent.includes('observed, static')).click()"
                )
                page.wait("document.querySelector('#details .detail-btn') !== null")
                page.evaluate("document.querySelector('#details .detail-btn').click()")
                page.wait("document.querySelector('#details')?.textContent.includes('a/one.py:1')")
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
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('[data-element=\"component:a\"]') !== null")
                assert (
                    page.evaluate(
                        'document.querySelector(\'[data-element="component:a"] '
                        ".uml-stereotype').textContent"
                    )
                    == "Package group · language unknown"
                )
                assert "Package group" in page.evaluate(
                    "document.querySelector('#structure-tree').textContent"
                )
                box = page.evaluate(
                    "(() => { const r = document.querySelector('[data-element=\"component:a\"]')"
                    ".getBoundingClientRect(); return {x:r.x+r.width/2, y:r.y+r.height/2}; })()"
                )
                for count in (1, 2):
                    for kind in ("mousePressed", "mouseReleased"):
                        page.send(
                            "Input.dispatchMouseEvent",
                            type=kind,
                            button="left",
                            clickCount=count,
                            **box,
                        )
                module = (
                    """document.querySelector('.map-plane [data-element="module:a.first.one"]')"""
                )
                page.wait(module + " !== null")
                assert (
                    page.evaluate("document.querySelectorAll('.map-plane .map-tile').length") == 15
                )
                assert page.evaluate("document.querySelector('.map-plane .map-group') === null")
                page.evaluate(module + ".click()")
                page.wait("document.querySelector('#details h2')?.textContent === 'a.first.one'")
                assert page.evaluate(
                    "document.querySelector('#details').textContent.includes('Outgoing Import')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)
