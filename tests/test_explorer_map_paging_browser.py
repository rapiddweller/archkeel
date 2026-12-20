# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check scope paging and request order through the browser."""

import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import _new_studio_store

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.map import views as explorer_map

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_map_waits_for_all_pages_and_retries_without_committing_stale_scopes(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    native_schema: str,
) -> None:
    projected = []
    project = explorer_map.map_project

    def count_projection(db, parent, *args, **kwargs):
        projected.append(parent)
        return project(db, parent, *args, **kwargs)

    monkeypatch.setattr(explorer_map, "map_project", count_projection)
    snapshot = tmp_path / "paged.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [(f"component:{name}", name) for name in ("A", "B")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','component:A',?,'{}')",
            [(f"module:{name}", name, name + ".rs") for name in ("a", "b")],
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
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
                            const serverCursor = requestedCursor.replace(
                                /:\\d+$/, ':' + requestedOffset / 200);
                            url.searchParams.set('cursor', serverCursor);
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
                            page.next_cursor = page.next_cursor.replace(
                                /:\\d+$/, ':' + (requestedOffset + 200));
                        }
                        return new Response(JSON.stringify(page), {
                            headers: {'Content-Type': 'application/json'}
                        });
                    };
                })()""",
                )
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                ready = "document.getElementById('architecture-notice').dataset.scopeState"
                row = """document.querySelector('[data-component-id="component:A"]')"""
                open_a = row + ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
                page.wait(ready + " === 'complete'")
                page.wait(row + " !== null")
                page.evaluate("window.holdPage = true")
                page.evaluate(open_a)
                page.wait("typeof window.releasePage === 'function'")
                assert page.evaluate(ready) == "loading"
                assert page.evaluate(
                    """!document.querySelector('.studio-whiteboard [data-id="module:a"]')"""
                )
                page.evaluate("document.getElementById('mode-explore').click()")
                page.wait(ready + " === 'complete'")
                page.evaluate(
                    "window.releasePage(); window.holdPage = false; window.failPage = true"
                )
                page.evaluate(open_a)
                page.wait(ready + " === 'partial'")
                assert "Second page did not load." in page.evaluate(
                    "document.getElementById('architecture-notice').textContent"
                )
                assert (
                    page.evaluate(
                        "document.querySelector('#scope-breadcrumbs [aria-current]').textContent"
                    )
                    == "System"
                )
                page.evaluate(
                    "window.failPage = false; "
                    "document.querySelector('#architecture-notice button').click()"
                )
                page.wait(ready + " === 'complete'")
                modules = """[...document.querySelectorAll('.react-flow__node[data-id^="module:"]')]
                    .map(node => node.dataset.id).sort()"""
                page.wait(f"({modules}).length === 2")
                assert page.evaluate(modules) == ["module:a", "module:b"]
                assert projected.count("component:A") == 1
                page.evaluate("document.getElementById('mode-explore').click()")
                page.wait(ready + " === 'complete'")
                page.evaluate(open_a)
                page.wait(ready + " === 'complete'")
                assert projected.count("component:A") == 2
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(ready + " === 'complete'")
                page.wait(row + " !== null")
                page.evaluate("window.changeSnapshot = true")
                page.evaluate(open_a)
                page.wait(ready + " === 'partial'")
                assert "same snapshot and scope" in page.evaluate(
                    "document.getElementById('architecture-notice').textContent"
                )
                page.evaluate(
                    "window.changeSnapshot = false; "
                    "document.querySelector('#architecture-notice button').click()"
                )
                page.wait(ready + " === 'complete'")
        finally:
            server.shutdown()
            running.result(timeout=5)
