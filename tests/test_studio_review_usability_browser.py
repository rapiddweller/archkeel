# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser E2E tests for #2532 D3/D4/Target-disclosure review usability."""

from __future__ import annotations

import json
import re
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY, open_studio, publish, studio, topology
from test_explorer_review_query import node, scan_repo
from test_studio_review_comparison_browser import write_review_repo
from test_studio_ux_context_browser import _drag_mouse

from archkeel.cli import core_target
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer.snapshot.store import SnapshotIdentity

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_studio_io_boundary_packages_neighbors_and_component_inspector(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo_io"
    write_review_repo(root)
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    server = _ExplorerServer(snap, root, 0, fingerprint=fp, core=lambda: release_core)
    with (
        server,
        ThreadPoolExecutor() as pool,
        browser(tmp_path / "chrome", width=1440, height=1000) as page,
    ):
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, timeout=30)
            io_btn = '[data-id="component:io"] .ak-wb-card-button'
            app_btn = '[data-id="component:app"] .ak-wb-card-button'
            page.wait(f"document.querySelector({json.dumps(app_btn)}) !== null", timeout=15)
            page.evaluate(
                f"document.querySelector({json.dumps(app_btn)})"
                ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
            )
            page.wait(f"document.querySelector({json.dumps(io_btn)}) !== null", timeout=15)

            # D3: IO boundary grants + neighbor focus filter + unit-labeled counts.
            page.select_map_card(f"document.querySelector({json.dumps(io_btn)})")
            page.wait(
                "document.querySelector('#selection-details"
                ' [data-review-section="boundary"]\') !== null',
                timeout=15,
            )
            boundary_text = page.evaluate(
                "document.querySelector('#selection-details"
                ' [data-review-section="boundary"]\').innerText'
            )
            assert "Inbound grants" in boundary_text and "1 declared grants" in boundary_text
            assert "Declared (0)" not in boundary_text

            page.facet("imports")
            page.show_line_counts()
            page_count = "document.querySelector('.ak-wb-page-count').innerText"
            page.wait(f"{page_count}.includes('published import records')")
            assert "drawn relationships" in page.evaluate(page_count)
            page.select_control("#neighbor-focus select", "in")
            page.wait("document.querySelectorAll('.ak-wb-edge-inbound').length >= 1", timeout=10)
            assert page.evaluate("document.querySelectorAll('.ak-wb-edge-outbound').length") == 0
            assert "hidden by in filter" in page.evaluate(page_count)

            # D3: Drill into IO and expand existing package/directory without new components.
            page.select_control("#neighbor-focus select", "both")
            page.wait(f"document.querySelector({json.dumps(io_btn)}) !== null", timeout=15)
            page.evaluate(
                f"document.querySelector({json.dumps(io_btn)})"
                ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
            )
            page.wait(
                "document.querySelector('#scope-breadcrumbs')"
                ".innerText.toLowerCase().includes('io')",
                timeout=15,
            )
            if page.evaluate("document.querySelector('.ak-wb-card[data-kind=directory]') !== null"):
                page.evaluate(
                    "document.querySelector('.ak-wb-card[data-kind=directory] button').click()"
                )
                page.wait(READY, timeout=15)

            # Return to app scope and switch to Design -> Component Inspector on IO.
            page.evaluate(
                "[...document.querySelectorAll('#scope-breadcrumbs button')]"
                ".find(b => b.textContent.trim().toLowerCase() === 'app').click()"
            )
            page.wait(f"document.querySelector({json.dumps(io_btn)}) !== null", timeout=15)
            page.wait(
                "document.querySelector('[data-id=\"component:io\"].selected') !== null"
                " && document.querySelector('#selection-details')?.innerText.includes('io')",
                timeout=15,
            )
            assert (
                page.evaluate(
                    "String(document.querySelector('#neighbor-focus select')?.value === 'both')"
                )
                == "true"
            )

            # D4: Section order + NO contradictory "No signatures or data types" text on IO!
            page.evaluate("document.getElementById('mode-design').click()")
            page.wait("document.getElementById('mode-design').ariaPressed === 'true'", timeout=15)
            io_card = '[data-id="component-card:component:io"]'
            page.wait(f"document.querySelector({json.dumps(io_card)}) !== null", timeout=15)
            page.evaluate(f"document.querySelector({json.dumps(io_card)}).click()")
            page.wait(
                "document.querySelector('#selection-details .di-section') !== null", timeout=15
            )
            sections = page.evaluate(
                "[...document.querySelectorAll('#selection-details .di-section > .di-label')]"
                ".map(el => el.textContent.trim().toLowerCase())"
            )
            assert sections[:4] == [
                "purpose",
                "provided interfaces",
                "consumer components",
                "required dependencies",
            ], sections
            assert "relevant verification findings" in sections
            has_raw_details = page.evaluate(
                "[...document.querySelectorAll('#selection-details details')]"
                ".some(d => d.textContent.includes('Raw flat bindings'))"
            )
            di_text = page.evaluate("document.querySelector('#selection-details').textContent")
            assert (
                "No signatures or data types are published. This is not an interface."
                not in di_text
            )
            assert has_raw_details is True
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_studio_partial_call_list_and_target_missing_verification_disclosure(
    tmp_path: Path, release_core: Path
) -> None:
    # Part 1: Partially resolved call list separates known targets from unresolved sites.
    topo = {
        "version": 1,
        "system_parts": [],
        "layers": [],
        "components": [
            {"id": "caller", "name": "caller", "parent": None, "layer": None},
            {"id": "callee", "name": "callee", "parent": None, "layer": None},
        ],
        "requires": [],
        "interfaces": [],
        "modules": [
            {
                "id": "module:app.caller",
                "name": "app.caller",
                "component": "caller",
                "path": "src/caller.py",
            },
            {
                "id": "module:app.callee",
                "name": "app.callee",
                "component": "callee",
                "path": "src/callee.py",
            },
        ],
        "edges": [],
        "explorer": [
            {
                "part": None,
                "language": "python",
                "files": [],
                "symbols": [
                    {
                        "id": "callee_fn",
                        "name": "app.callee.fn",
                        "kind": "function",
                        "module": "app.callee",
                        "visibility": "public",
                    }
                ],
                "calls": [
                    {
                        "id": "CALL-partial",
                        "source_module": "app.caller",
                        "target_definition_id": "callee_fn",
                        "targets": ["app.callee.fn"],
                        "expression": "fn()",
                        "status": "partially_resolved",
                        "count": 3,
                        "candidate_count": 2,
                        "evidence_ids": ["EVD-1"],
                    }
                ],
                "imports": [],
            }
        ],
        "locations": {"EVD-1": {"path": "src/caller.py", "line": 4}},
    }
    snap = publish(tmp_path, topo)
    with studio(tmp_path, snap) as (page, url):
        open_studio(page, url)
        caller_btn = '[data-id="component:caller"] .ak-wb-card-button'
        mod_btn = '[data-id="module:app.caller"] .ak-inventory-item'
        page.wait(f"document.querySelector({json.dumps(caller_btn)}) !== null", timeout=15)
        page.evaluate(
            f"document.querySelector({json.dumps(caller_btn)})"
            ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
        )
        page.wait(f"document.querySelector({json.dumps(mod_btn)}) !== null", timeout=10)
        page.evaluate(f"document.querySelector({json.dumps(mod_btn)}).click()")
        page.wait("document.querySelector('#selection-details') !== null", timeout=10)
        page.evaluate(
            "[...document.querySelectorAll('#selection-details summary')]"
            ".find(s => s.textContent.includes('Observed calls')).click()"
        )
        split_sel = "#selection-details details[open] .inspector-call-split"
        page.wait(f"document.querySelector({json.dumps(split_sel)}) !== null", timeout=10)
        split_text = page.evaluate(f"document.querySelector({json.dumps(split_sel)}).innerText")
        assert "Known resolved targets" in split_text
        assert "Unresolved sites:" in split_text

    # Part 2: Target mode discloses missing verification without PASS/FAIL/UNKNOWN/findings.
    target_root = tmp_path / "target_repo"
    (target_root / "provider").mkdir(parents=True)
    (target_root / "consumer").mkdir(parents=True)
    (target_root / ".archkeel.json").write_text(json.dumps(node("app")), encoding="utf-8")
    (target_root / "provider" / ".archkeel.json").write_text(
        json.dumps(
            node(
                "provider",
                provides=[
                    {
                        "id": "api",
                        "operations": [
                            {"name": "fetch", "binding": "app.provider:fetch"},
                            {
                                "name": "future",
                                "binding": "app.provider:future",
                                "lifecycle": "planned",
                            },
                        ],
                    }
                ],
            )
        ),
        encoding="utf-8",
    )
    (target_root / "consumer" / ".archkeel.json").write_text(
        json.dumps(
            node(
                "consumer",
                requires=[
                    {"component": "provider", "rationale": "Use API.", "through": ["api.fetch"]}
                ],
            )
        ),
        encoding="utf-8",
    )
    contract = core_target.read_contract(target_root.resolve(), release_core)
    t_snap = tmp_path / "target.sqlite3"
    core_target.publish_target(
        t_snap, target_root, SnapshotIdentity(contract.revision.digest, "p", "target"), contract
    )
    t_server = _ExplorerServer(t_snap, target_root, 0)
    with (
        t_server,
        ThreadPoolExecutor() as pool,
        browser(tmp_path / "target_chrome", width=1440, height=900) as page,
    ):
        running = pool.submit(t_server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{t_server.server_port}/")
            page.wait(READY, timeout=30)
            page.wait(
                "document.querySelectorAll('.ak-uml-stage .react-flow__edge').length >= 1",
                timeout=15,
            )
            page.evaluate("document.querySelector('.ak-uml-stage .react-flow__edge').focus()")
            page.press("Enter")
            page.wait(
                "document.querySelector('[data-missing-verification=\"true\"]') !== null",
                timeout=15,
            )
            body = page.evaluate("document.body.innerText")
            assert "Target snapshot holds declared contract intent without a source scan" in body
            assert not re.search(r"\b(?:PASS|FAIL|UNKNOWN)\b|coverage|findings|windows", body, re.I)
        finally:
            t_server.shutdown()
            running.result(timeout=5)


def test_studio_import_bundle_keeps_original_counts_and_pages_each_kind(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology([], 2, part=False, requires=False))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source=r"""{
              const request = window.fetch;
              const observed = (source, target, total, kind, resolution) => {
                const id = source + "-" + kind;
                return {id, aggregate_id: id + "-aggregate", source, target, count: total, kind,
                        resolution, origin: "observed_static", drawn: true, scope_class: "internal",
                        aggregate: true};
              };
              const maps = [
                observed("component:flat-0", "component:flat-1", 25, "import", "resolved"),
                observed("component:flat-0", "component:flat-1", 19, "import_site", "local"),
                observed("component:flat-1", "component:flat-0", 51, "import", "resolved"),
                observed("component:flat-1", "component:flat-0", 52, "import_site", "local"),
              ];
              window.fetch = async (...args) => {
                const url = new URL(args[0], location.href);
                const aggregateId = url.searchParams.get("aggregate");
                const aggregate = maps.find(edge => edge.aggregate_id === aggregateId);
                if (url.pathname === "/api/v1/relations" && aggregate) {
                  const limit = Number(url.searchParams.get("limit"));
                  const cursor = url.searchParams.get("cursor");
                  const start = cursor ? Number(cursor.slice(cursor.lastIndexOf("-") + 1)) + 1 : 1;
                  const end = Math.min(aggregate.count, start + limit - 1);
                  const items = Array.from({length: end - start + 1}, (_, offset) => ({
                    id: aggregate.id + "-" + (start + offset), kind: aggregate.kind,
                    resolution: aggregate.resolution, source: aggregate.source,
                    target: aggregate.target
                  }));
                  return Response.json({snapshot: window.publishedSnapshot, items,
                    origin_counts: [], total: aggregate.count,
                    next_cursor: end < aggregate.count ? items.at(-1).id : null});
                }
                if (url.pathname === "/api/v1/evidence") {
                  const relation = maps.find(edge => edge.id === url.searchParams.get("relation"));
                  if (relation) return Response.json({snapshot: window.publishedSnapshot,
                    relation, items: [], total: 0,
                    evidence_total: 1, evidence_truncated: true, next_cursor: null});
                }
                const response = await request(...args);
                if (url.pathname !== "/api/v1/map" || url.searchParams.get("parent") !== "system") {
                  return response;
                }
                const data = await response.json();
                window.publishedSnapshot = data.snapshot;
                data.edges = maps;
                data.edge_total = maps.length;
                data.scope_counts.internal = {drawn: maps.length, not_drawn: 0, underlying: 147};
                return Response.json(data);
              };
            }""",
        )
        open_studio(page, url)
        page.facet("imports")
        page.show_line_counts()
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2", timeout=15)
        assert "2 drawn relationships (4 published import records)" in page.evaluate(
            "document.querySelector('.ak-wb-page-count').innerText"
        )

        def select_pair(source: str) -> None:
            prefix = json.dumps(f"Observed relation · {source} · ")
            page.evaluate(
                "[...document.querySelectorAll('.react-flow__edge')]"
                f".find(edge => edge.ariaLabel.startsWith({prefix}))"
                ".dispatchEvent(new MouseEvent('click', {bubbles:true}))"
            )

        select_pair("flat-0")
        preview = page.evaluate(
            "document.querySelector('[aria-label=\"Published relationship\"]').innerText"
        )
        assert "import · resolved · 25 underlying" in preview
        assert "import_site · local · 19 underlying" in preview
        assert "44 underlying" not in preview
        page.inspect_line()
        for kind, resolution, count in (("import", "resolved", 25), ("import_site", "local", 19)):
            selector = f'details[data-relation-id="component:flat-0-{kind}"]'
            row = f"document.querySelector({json.dumps(selector)})"
            page.wait(f"{row} !== null", timeout=10)
            page.evaluate(f"{row}.open = true; {row}.querySelector('details').open = true")
            text = page.evaluate(f"{row}.innerText")
            assert f"Kind\n{kind}" in text and f"Resolution\n{resolution}" in text
            assert f"Count\n{count}" in text
            page.evaluate(
                f"[...{row}.querySelectorAll('details')]"
                ".find(d => d.querySelector('summary').textContent==='Evidence sites').open=true"
            )
            page.wait(
                f"{row}.innerText.includes('Some source locations were not retained.')", timeout=10
            )

        select_pair("flat-1")
        page.inspect_line()
        for kind, total in (("import", 51), ("import_site", 52)):
            selector = f'details[data-relation-id="component:flat-1-{kind}"]'
            row = f"document.querySelector({json.dumps(selector)})"
            group = f"{row}.querySelector('details[data-aggregate-id]')"
            page.wait(f"{row} !== null", timeout=10)
            aggregate_id = f"component:flat-1-{kind}-aggregate"
            assert page.evaluate(f"{group}.dataset.aggregateId") == aggregate_id
            page.evaluate(f"{row}.open = true; {group}.open = true")
            page.wait(f"{group}.querySelectorAll('.inspector-relation').length === 50", timeout=10)
            page.evaluate(f"{group}.querySelector('button').click()")
            child_count = f"{group}.querySelectorAll('.inspector-relation').length"
            page.wait(f"{child_count} === {total}", timeout=10)


def test_neighbors_filter_nodes_keep_anchor_and_restore_overview(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology([], 4, part=False, requires=False))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source=r"""{const original = window.fetch;
          window.fetch = async (...args) => {
            const response = await original(...args); const u = new URL(args[0], location.href);
            if(u.pathname!=='/api/v1/map'||u.searchParams.get('parent')!=='system')return response;
            const d = await response.json(); d.edges=[[0,0],[1,0],[0,2],[2,3]].map(([a,b],i)=>({
              id: `edge-${i}`, source: `component:flat-${a}`, target: `component:flat-${b}`,
              kind: 'import', resolution: 'resolved', origin: 'observed_static',
              drawn: true, scope_class: 'internal'}));
            d.edge_total = d.edges.length; return Response.json(d);};}""",
        )
        open_studio(page, url)
        card_node = "document.querySelector('[data-id=\"component:flat-0\"]')"
        card_pos = f"{card_node}.style.transform"
        viewport_pos = "document.querySelector('.react-flow__viewport').style.transform"
        card_box = (
            f"(() => {{const r = {card_node}.getBoundingClientRect(); "
            "return {x:r.x+r.width/2,y:r.y+r.height/2}})()"
        )
        pane_box = (
            "(() => {const r = document.querySelector('.react-flow__pane')"
            ".getBoundingClientRect(); return {x:r.x+25,y:r.y+25}})()"
        )
        positions_expr = (
            "[...document.querySelectorAll('.react-flow__node')]"
            ".map(e => [e.dataset.id, e.style.transform])"
        )
        selected = "document.querySelector('[data-id=\"component:flat-3\"].selected')"
        page.facet("imports")
        page.show_line_counts()
        page.wait("document.querySelectorAll('.react-flow__edge').length === 4", timeout=15)
        page.select_control("#neighbor-focus select", "out")
        assert page.evaluate("document.querySelector('#neighbor-focus select').disabled")
        assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 4
        card = page.evaluate(card_box)
        original_card = page.evaluate(card_pos)
        _drag_mouse(page, card["x"], card["y"], card["x"] + 45, card["y"] + 35)
        page.wait(f"{card_pos} !== {json.dumps(original_card)}", timeout=10)
        pane = page.evaluate(pane_box)
        original_view = page.evaluate(viewport_pos)
        _drag_mouse(page, pane["x"], pane["y"], pane["x"] + 40, pane["y"] + 30)
        page.wait(f"{viewport_pos} !== {json.dumps(original_view)}", timeout=10)
        page.select_map_card("document.querySelector('[data-id=\"component:flat-0\"]')")
        viewport = page.evaluate(viewport_pos)
        positions = page.evaluate(positions_expr)
        page.select_control("#neighbor-focus select", "both")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 3", timeout=15)
        assert page.evaluate("document.querySelectorAll('.react-flow__node').length") == 3
        assert "3 visible lines · 1 hidden" in page.evaluate(
            "document.querySelector('.ak-wb-page-count').innerText"
        )
        card = page.evaluate(card_box)
        initial_card = page.evaluate(card_pos)
        _drag_mouse(page, card["x"], card["y"], card["x"] + 45, card["y"] + 35)
        page.wait(f"{card_pos} !== {json.dumps(initial_card)}", timeout=10)
        pane = page.evaluate(pane_box)
        focus_view = page.evaluate(viewport_pos)
        _drag_mouse(page, pane["x"], pane["y"], pane["x"] + 40, pane["y"] + 30)
        page.wait(f"{viewport_pos} !== {json.dumps(focus_view)}", timeout=10)
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', {bubbles:true}))"
        )
        page.wait("document.querySelectorAll('.react-flow__edge').length === 3", timeout=15)
        assert page.evaluate("document.querySelectorAll('.react-flow__node').length") == 3
        for direction in ("in", "out"):
            page.select_control("#neighbor-focus select", direction)
            page.wait("document.querySelectorAll('.react-flow__edge').length === 2", timeout=15)
            assert page.evaluate("document.querySelectorAll('.react-flow__node').length") == 2
        page.select_control("#neighbor-focus select", "both")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 3", timeout=15)
        page.evaluate(
            "document.querySelector('#search').value = 'flat-3'; "
            "document.querySelector('#search-form').requestSubmit()"
        )
        page.wait(
            "document.querySelector('[data-result-id=\"component:flat-3\"] button') !== null",
            timeout=15,
        )
        page.evaluate(
            "document.querySelector('[data-result-id=\"component:flat-3\"] button').click()"
        )
        page.wait(f"{selected} !== null", timeout=15)
        assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 1
        assert page.evaluate("document.querySelectorAll('.react-flow__node').length") == 2
        page.select_control("#neighbor-focus select", "all")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 4", timeout=15)
        page.wait(f"{viewport_pos} === {json.dumps(viewport)}", timeout=15)
        assert page.evaluate(positions_expr) == positions
        page.select_control("#neighbor-focus select", "both")
        page.wait(f"{selected} !== null", timeout=15)
        page.evaluate(
            "document.querySelector('[data-id=\"component:flat-3\"]')"
            ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
        )
        page.wait(
            "document.querySelector('#scope-breadcrumbs').innerText.includes('flat-3')", timeout=15
        )
        page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
        page.wait(f"{selected} !== null", timeout=15)
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1", timeout=15)
        assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 1
