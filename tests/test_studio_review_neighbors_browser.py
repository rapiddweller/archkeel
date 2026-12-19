# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser checks for neighbor filtering and map context."""

import json
from pathlib import Path

import pytest
from studio_dataset import flat_snapshot, open_studio, studio
from test_studio_ux_context_browser import _drag_mouse

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_neighbors_filter_nodes_keep_anchor_and_restore_overview(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 4, part=False)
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
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1", timeout=15)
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
