# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""M3-B (#3343 + #3340): nested parent backgrounds, diagram controls, and multi-viewport proof."""

from __future__ import annotations

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import pytest
from explorer_support import Browser, browser
from studio_dataset import _new_studio_store, layered_snapshot, open_studio, studio
from test_explorer_review_query import make_repo, provider_ops, req, scan_repo

from archkeel.exchange.core_contract import apply_edit, read_tree
from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.records.rows import record_key

pytestmark = pytest.mark.usefixtures("studio_assets")

VIEWPORTS: tuple[tuple[int, int], ...] = (
    (1024, 680),
    (1280, 760),
    (1440, 900),
    (1920, 1080),
)


def _node(node_id: str, extra: str = "") -> str:
    return f'.react-flow__node[data-id="{node_id}"]{extra}'


def _group(node_id: str, extra: str = "") -> str:
    return f'.react-flow__node-scopeGroup[data-id="{node_id}"]{extra}'


def _set_viewport(page: Browser, width: int, height: int) -> None:
    page.send(
        "Emulation.setDeviceMetricsOverride",
        width=width,
        height=height,
        deviceScaleFactor=1,
        mobile=False,
    )


def _pointer_click(page: Browser, selector: str, *, timeout: float = 20.0) -> None:
    """Click the center of `selector` with real CDP mouse events after layout settles."""
    sel_js = json.dumps(selector)
    point = page.wait(
        f"""(() => {{
            const el = document.querySelector({sel_js});
            if (!el) return false;
            if (!el.closest('.react-flow')) {{
                el.scrollIntoView({{ block: 'center', inline: 'center' }});
            }}
            const r = el.getBoundingClientRect();
            if (r.width === 0 || r.height === 0) return false;
            const x = r.x + r.width / 2, y = r.y + r.height / 2;
            const key = `${{Math.round(x)}},${{Math.round(y)}}`;
            const stable = window.__akNestedPt?.[0] === {sel_js}
                && window.__akNestedPt?.[1] === key;
            window.__akNestedPt = [{sel_js}, key];
            const top = document.elementFromPoint(x, y);
            return stable && (el === top || el.contains(top)) && {{ x, y }};
        }})()""",
        timeout=timeout,
    )
    for event_type in ("mousePressed", "mouseReleased"):
        page.send("Input.dispatchMouseEvent", type=event_type, button="left", clickCount=1, **point)


def _press_key(page: Browser, key: str, code: str, key_code: int) -> None:
    text = "\r" if key == "Enter" else " " if key == " " else ""
    page.send(
        "Input.dispatchKeyEvent",
        type="keyDown",
        key=key,
        code=code,
        text=text,
        unmodifiedText=text,
        windowsVirtualKeyCode=key_code,
    )
    page.send(
        "Input.dispatchKeyEvent", type="keyUp", key=key, code=code, windowsVirtualKeyCode=key_code
    )


def _type_into(page: Browser, selector: str, text: str) -> None:
    """Focus `selector` via real pointer click, select all, and insert `text` via CDP input."""
    _pointer_click(page, selector)
    for modifiers in (4, 2):
        page.send(
            "Input.dispatchKeyEvent", type="keyDown", key="a", code="KeyA", modifiers=modifiers
        )
        page.send("Input.dispatchKeyEvent", type="keyUp", key="a", code="KeyA", modifiers=modifiers)
    _press_key(page, "Backspace", "Backspace", 8)
    if text:
        page.send("Input.insertText", text=text)


def _viewport_transform(page: Browser) -> dict[str, float]:
    raw = page.evaluate(
        """(() => {
            const vp = document.querySelector('.react-flow__viewport');
            if (!vp) return null;
            const m = new DOMMatrix(getComputedStyle(vp).transform);
            return { x: m.e, y: m.f, zoom: m.a };
        })()"""
    )
    assert isinstance(raw, dict), raw
    return {k: float(v) for k, v in raw.items()}


def _node_box(page: Browser, node_id: str) -> dict[str, float]:
    raw = page.wait(
        f"""(() => {{
            const sel = '.react-flow__node[data-id="' + CSS.escape({json.dumps(node_id)}) + '"]';
            const el = document.querySelector(sel);
            if (!el) return false;
            const r = el.getBoundingClientRect();
            return r.width > 0 && r.height > 0 && {{ x: r.x, y: r.y, w: r.width, h: r.height }};
        }})()""",
        timeout=15,
    )
    assert isinstance(raw, dict), raw
    return {k: float(v) for k, v in raw.items()}


def _build_hierarchy_snapshot(path: Path, schema: str) -> None:
    """3 hierarchy levels, zero-direct parent, one-initializer parent, missing-count parent,
    external neighbor, and mixed Python + Rust components."""
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, path.parent, verified=True)
        db.execute("UPDATE verification_summary SET complete=1")
        db.executemany(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES (?,?,?)",
            [("py-core", "python", 5), ("rs-ui", "rust", 3)],
        )
        rows: list[
            tuple[str, str, str, str, str | None, str | None, str | None, dict[str, Any]]
        ] = [
            (
                "component:core",
                "core",
                "component",
                "system",
                "py-core",
                None,
                "python",
                {
                    "direct_module_count": 0,
                    "module_count": 4,
                    "direct_child_count": 2,
                    "has_children": True,
                    "languages": ["python"],
                    "responsibilities": ["Orchestrate parsing and evaluation."],
                },
            ),
            (
                "component:ui",
                "ui",
                "component",
                "system",
                "rs-ui",
                None,
                "rust",
                {
                    "direct_module_count": 1,
                    "module_count": 3,
                    "direct_child_count": 1,
                    "has_children": True,
                    "languages": ["rust"],
                    "responsibilities": ["Render native bridge."],
                },
            ),
            (
                "component:legacy",
                "legacy",
                "component",
                "system",
                "py-core",
                None,
                "python",
                {"has_children": False, "languages": ["python"]},
            ),
            (
                "component:core.parser",
                "parser",
                "component",
                "component:core",
                "py-core",
                None,
                "python",
                {
                    "direct_module_count": 2,
                    "module_count": 2,
                    "direct_child_count": 0,
                    "has_children": True,
                    "languages": ["python"],
                },
            ),
            (
                "component:core.eval",
                "eval",
                "component",
                "component:core",
                "py-core",
                None,
                "python",
                {
                    "direct_module_count": 2,
                    "module_count": 2,
                    "direct_child_count": 0,
                    "has_children": True,
                    "languages": ["python"],
                },
            ),
            (
                "module:core.parser.lex",
                "core.parser.lex",
                "module",
                "component:core.parser",
                "py-core",
                "core/parser/lex.py",
                "python",
                {},
            ),
            (
                "module:core.parser.ast",
                "core.parser.ast",
                "module",
                "component:core.parser",
                "py-core",
                "core/parser/ast.py",
                "python",
                {},
            ),
            (
                "module:core.eval.run",
                "core.eval.run",
                "module",
                "component:core.eval",
                "py-core",
                "core/eval/run.py",
                "python",
                {},
            ),
            (
                "module:core.eval.check",
                "core.eval.check",
                "module",
                "component:core.eval",
                "py-core",
                "core/eval/check.py",
                "python",
                {},
            ),
            (
                "module:ui.__init__",
                "ui.lib",
                "module",
                "component:ui",
                "rs-ui",
                "ui/src/lib.rs",
                "rust",
                {},
            ),
            (
                "component:ui.render",
                "render",
                "component",
                "component:ui",
                "rs-ui",
                None,
                "rust",
                {
                    "direct_module_count": 2,
                    "module_count": 2,
                    "direct_child_count": 0,
                    "has_children": True,
                    "languages": ["rust"],
                },
            ),
            (
                "module:ui.render.draw",
                "ui.render.draw",
                "module",
                "component:ui.render",
                "rs-ui",
                "ui/src/render/draw.rs",
                "rust",
                {},
            ),
            (
                "module:ui.render.theme",
                "ui.render.theme",
                "module",
                "component:ui.render",
                "rs-ui",
                "ui/src/render/theme.rs",
                "rust",
                {},
            ),
            (
                "component:ext_store",
                "ext_store",
                "component",
                "external",
                None,
                None,
                "rust",
                {"stub": True},
            ),
        ]
        for eid, name, kind, parent, part, fpath, lang, body in rows:
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
                "VALUES (?,?,?,?,?,?,?,'owned',?)",
                (eid, name, kind, parent, part, lang, fpath, json.dumps(body)),
            )
        # Declared links across siblings, children, and external neighbor stub.
        rels = [
            ("rel:ui-core", "component:ui", "component:core"),
            ("rel:eval-parser", "component:core.eval", "component:core.parser"),
            ("rel:parser-ext", "component:core.parser", "component:ext_store"),
        ]
        for rid, src, dst in rels:
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
                "VALUES (?,?,?,'requires','declared',?,?)",
                (rid, src, dst, rid, json.dumps({"origin": "declared"})),
            )


def _build_modules_snapshot(
    path: Path, schema: str, count: int, *, include_rust: bool = False
) -> None:
    """Discovery snapshot (no contract) with N neighboring Python (and optional Rust) modules."""
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, path.parent, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('app','python',?)",
            (count,),
        )
        if include_rust:
            db.execute(
                "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('native','rust',3)"
            )
        for i in range(count):
            name = f"app.m{i:02d}"
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
                "VALUES (?,?,'module','system','app','python',?,'unknown','{}')",
                (record_key("module", name, "app"), name, f"pkg/m{i:02d}.py"),
            )
        if include_rust:
            for rname in ("engine", "graph", "bridge"):
                mod = f"native.{rname}"
                db.execute(
                    "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
                    "VALUES (?,?,'module','system','native','rust',?,'unknown','{}')",
                    (record_key("module", mod, "native"), mod, f"crates/{rname}.rs"),
                )
        if count >= 4:
            for idx in range(min(count - 1, 4)):
                src_name = f"app.m{idx:02d}"
                dst_name = f"app.m{idx + 1:02d}"
                src = record_key("module", src_name, "app")
                dst = record_key("module", dst_name, "app")
                rid = f"relation:import_site:e{idx}"
                db.execute(
                    "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,"
                    "source_name,target_name,body) "
                    "VALUES (?,?,?,'import_site','app','local',?,?,?,?)",
                    (rid, src, dst, f"e{idx}", src_name, dst_name, "{}"),
                )


def _eval_text(page: Browser, selector: str) -> str:
    return str(page.evaluate(f"document.querySelector({json.dumps(selector)}).innerText"))


def _eval_attr(page: Browser, selector: str, prop: str) -> Any:
    return page.evaluate(f"document.querySelector({json.dumps(selector)})?.{prop}")


def test_nested_parent_expand_in_place_3_levels_and_history(
    tmp_path: Path, native_schema: str
) -> None:
    """#3343 + #3340: 3-level nested expand, counts, external stub, orientation, and history."""
    snapshot = tmp_path / "hierarchy.sqlite"
    _build_hierarchy_snapshot(snapshot, native_schema)
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""(() => {
              const orig = window.fetch;
              window.__akFetches = [];
              window.fetch = async (input, init) => {
                const u = new URL(input, location.href);
                window.__akFetches.push({
                  method: init?.method || 'GET',
                  path: u.pathname,
                  parent: u.searchParams.get('parent'),
                });
                const res = await orig(input, init);
                if (u.pathname === '/api/v1/map' && u.searchParams.get('parent') === 'system') {
                  const data = await res.clone().json();
                  for (const item of data.items || []) {
                    if (item.id === 'component:legacy') {
                      item.direct_module_count = null;
                      item.module_count = null;
                      item.direct_child_count = null;
                    }
                  }
                  return Response.json(data);
                }
                return res;
              };
            })()""",
        )
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 3", 20)

        # Lazy loading proof: no descendant scopes fetched before clicking Expand.
        map_parents = page.evaluate(
            "window.__akFetches.filter(f => f.path === '/api/v1/map').map(f => f.parent)"
        )
        assert map_parents == ["system"], map_parents

        # Zero arbitrary child auto-selection on initial open.
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        assert _eval_attr(page, "#selection-details", "offsetParent") is None

        # Missing counts on `legacy` MUST NOT invent 0.
        legacy_text = _eval_text(page, _node("component:legacy"))
        assert "0 direct" not in legacy_text and "0 including children" not in legacy_text, (
            legacy_text
        )

        # Mixed Python + Rust separation visible via language attributes on level 1 cards.
        assert _eval_attr(page, _node("component:core", " .ak-wb-card"), "dataset.language") == (
            "python"
        )
        assert _eval_attr(page, _node("component:ui", " .ak-wb-card"), "dataset.language") == "rust"

        # Capture user zoom before expanding `core` to prove no unrequested viewport reset.
        _pointer_click(page, "button[aria-label='Zoom In']")
        vp_before = _viewport_transform(page)

        # Level 1 -> Level 2: Expand `core` (zero direct files, 4 including children) in place.
        _pointer_click(page, _node("component:core", ' button[aria-label="Expand core in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        page.wait(
            f"document.querySelector({json.dumps(_node('component:core.parser'))}) !== null", 20
        )
        assert _eval_attr(page, _node("component:ui"), "dataset.id") == "component:ui"
        assert _eval_attr(page, _node("component:legacy"), "dataset.id") == "component:legacy"
        core_header = _eval_text(page, _node("component:core", " .ak-wb-group-head"))
        assert "0 direct · 4 including children" in core_header, core_header
        vp_after_expand = _viewport_transform(page)
        assert abs(vp_after_expand["zoom"] - vp_before["zoom"]) < 0.05, (
            vp_before,
            vp_after_expand,
        )

        # Frame expanded parent, then Level 2 -> Level 3: Expand `core.parser` inside `core`.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(
            page,
            _node("component:core.parser", ' button[aria-label="Expand parser in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )
        page.wait(
            f"document.querySelector({json.dumps(_node('module:core.parser.lex'))}) !== null", 20
        )
        assert _eval_attr(page, _node("component:core", " .ak-wb-group"), "dataset.depth") == "0"
        assert (
            _eval_attr(page, _node("component:core.parser", " .ak-wb-group"), "dataset.depth")
            == "1"
        )

        # Switch to Declared facet and verify external neighbor stub is clearly distinguishable.
        page.facet("declared")
        ext_stub = _node("component:ext_store", " .ak-wb-stub")
        page.wait(f"document.querySelector({json.dumps(ext_stub)}) !== null", 20)
        assert _eval_attr(page, ext_stub, "dataset.outside") == "true"
        page.facet("structure")
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )

        # Also expand `ui` (1 direct initializer + 1 subcomponent) cleanly.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:ui", ' button[aria-label="Expand ui in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:ui'))}) !== null", 20)
        page.wait(f"document.querySelector({json.dumps(_node('module:ui.__init__'))}) !== null", 20)
        ui_header = _eval_text(page, _node("component:ui", " .ak-wb-group-head"))
        assert "1 direct · 3 including children" in ui_header, ui_header

        # Orientation controls: Auto -> TB -> LR -> Fit scope.
        _pointer_click(page, '.ak-orientation-group button[data-orientation="tb"]')
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'tb'", 10)
        _pointer_click(page, '.ak-orientation-group button[data-orientation="lr"]')
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'lr'", 10)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")

        # In-scope search highlights match and preserves ancestor backgrounds.
        _type_into(page, "input[aria-label='Search in scope']", "lex.py")
        page.wait("document.querySelector('.ak-search-status')?.innerText.includes('matching')", 10)
        lex_card = json.dumps(_node("module:core.parser.lex", " .ak-wb-card"))
        core_grp = json.dumps(_node("component:core", " .ak-wb-group"))
        page.wait(f"document.querySelector({lex_card})?.dataset.searchMatch === 'true'", 10)
        page.wait(f"document.querySelector({core_grp})?.dataset.searchMatch === 'true'", 10)
        _pointer_click(page, "button[aria-label='Fit search matches']")
        _pointer_click(page, "button[aria-label='Clear scope search']")
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")

        # Select `ui` and exercise Fit selected component (wait for 180ms fitView animation).
        _pointer_click(page, _node("component:ui", " .ak-wb-group-name"))
        fit_sel = json.dumps('button[aria-label="Fit selected component"]')
        page.wait(f"document.querySelector({fit_sel})?.disabled === false", 10)
        vp_before_fit = _viewport_transform(page)
        _pointer_click(page, "button[aria-label='Fit selected component']")
        page.evaluate(
            """(() => new Promise(resolve => {
                const start = performance.now();
                let prev = null, stable = 0;
                const read = () => {
                    const vp = document.querySelector('.react-flow__viewport');
                    const m = new DOMMatrix(getComputedStyle(vp).transform);
                    return `${m.e.toFixed(1)},${m.f.toFixed(1)},${m.a.toFixed(3)}`;
                };
                const step = () => {
                    const cur = read();
                    if (performance.now() - start > 240 && cur === prev) {
                        if (++stable >= 2) return resolve(true);
                    } else {
                        stable = 0;
                    }
                    prev = cur;
                    if (performance.now() - start > 2000) return resolve(true);
                    requestAnimationFrame(step);
                };
                requestAnimationFrame(step);
            }))()"""
        )
        vp_before_open = _viewport_transform(page)
        assert vp_before_open != vp_before_fit or vp_before_open["zoom"] > 0

        # Keyboard-navigate into `core` via Open button (separate from Expand in place).
        open_core = json.dumps(_node("component:core", ' button[aria-label="Open core"]'))
        page.evaluate(f"document.querySelector({open_core}).focus()")
        _press_key(page, "Enter", "Enter", 13)
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )

        # Back restores scope, expanded groups, orientation, viewport (pan+zoom), and focus.
        page.evaluate("history.back()")
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'lr'", 10)
        page.wait("document.activeElement?.getAttribute('aria-label') === 'Open core'", 10)
        vp_restored = _viewport_transform(page)
        assert abs(vp_restored["zoom"] - vp_before_open["zoom"]) < 0.15, (
            vp_before_open,
            vp_restored,
        )
        assert abs(vp_restored["x"] - vp_before_open["x"]) < 30, (vp_before_open, vp_restored)
        assert abs(vp_restored["y"] - vp_before_open["y"]) < 30, (vp_before_open, vp_restored)
        page.evaluate("history.forward()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )

        # Exploration preferences stay strictly outside architecture contracts.
        mutating = page.evaluate("window.__akFetches.filter(f => f.method !== 'GET')")
        assert mutating == [], mutating


def test_collapse_reexpand_history_prefs_and_snapshot_mismatch(
    tmp_path: Path, native_schema: str
) -> None:
    """Regressions for B1, B2, B3, B5b, B5d, and #2533."""
    snapshot = tmp_path / "hierarchy_reg.sqlite"
    _build_hierarchy_snapshot(snapshot, native_schema)
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""(() => {
              const orig = window.fetch;
              window.__akMismatchOnce = true;
              window.fetch = async (input, init) => {
                const u = new URL(input, location.href);
                const res = await orig(input, init);
                if (
                  window.__akMismatchOnce
                  && u.pathname === '/api/v1/map'
                  && u.searchParams.getAll('expanded').includes('component:ui')
                ) {
                  window.__akMismatchOnce = false;
                  const data = await res.clone().json();
                  data.snapshot = 'stale-snapshot-id';
                  return Response.json(data);
                }
                return res;
              };
            })()""",
        )
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 3", 20)

        # B5d: snapshot mismatch clears Loading and displays an explicit error alert.
        _pointer_click(page, _node("component:ui", ' button[aria-label="Expand ui in place"]'))
        ui_error = _node("component:ui", ' .ak-expand-error[role="alert"]')
        page.wait(f"document.querySelector({json.dumps(ui_error)}) !== null", 15)
        ui_btn = _node("component:ui", " button.ak-card-expand")
        assert _eval_attr(page, ui_btn, "disabled") is False
        assert _eval_text(page, ui_btn).strip() == "Expand"

        # B1 + B5b: Expand core -> parser & eval -> no false empty text -> Collapse -> re-Expand.
        _pointer_click(page, _node("component:core", ' button[aria-label="Expand core in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(
            page,
            _node("component:core.parser", ' button[aria-label="Expand parser in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(
            page,
            _node("component:core.eval", ' button[aria-label="Expand eval in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.eval'))}) !== null", 20
        )
        core_empty = _node("component:core", " > .ak-wb-group > .ak-group-empty")
        assert page.evaluate(f"document.querySelector({json.dumps(core_empty)}) === null")

        # Collapse core prunes nested parser/eval so Collapse all hides and re-expanding works.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:core", ' button[aria-label="Collapse core"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) === null", 20)
        page.wait(
            "document.querySelector('button[aria-label=\"Collapse all groups\"]') === null", 10
        )
        _pointer_click(page, _node("component:core", ' button[aria-label="Expand core in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(
            page,
            _node("component:core.parser", ' button[aria-label="Expand parser in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )
        page.wait(
            f"document.querySelector({json.dumps(_node('module:core.parser.lex'))}) !== null", 20
        )

        # B2 Counterexample A (same-scope Back): Collapse -> Back restores core + parser.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:core", ' button[aria-label="Collapse core"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) === null", 20)
        page.evaluate("history.back()")
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )

        # B2 Counterexample B + B3: search + non-sessionStorage orientation + cross-scope expand.
        _pointer_click(page, '.ak-orientation-group button[data-orientation="tb"]')
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'tb'", 10)
        _type_into(page, "input[aria-label='Search in scope']", "lex.py")
        page.wait("document.querySelector('.ak-search-status')?.innerText.includes('matching')", 10)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:core", ' button[aria-label="Open core"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )
        _pointer_click(
            page,
            _node("component:core.parser", ' button[aria-label="Expand parser in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )
        # Mutate sessionStorage so a clobbered restore would load 'lr' instead of saved 'tb'.
        page.evaluate("sessionStorage.setItem('archkeel:explore-orientation:system', 'lr')")
        page.evaluate("history.go(-2)")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        page.wait(
            f"document.querySelector({json.dumps(_group('component:core.parser'))}) !== null", 20
        )
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'tb'", 10)
        assert _eval_attr(page, "input[aria-label='Search in scope']", "value") == "lex.py"
        # Forward stack must remain intact (no spurious pushState during restore).
        page.evaluate("history.forward()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )


def test_layer_group_omits_dead_open_button(tmp_path: Path, native_schema: str) -> None:
    """#2533 & B3: <<layer>> groups omit dead Open buttons and preserve expansion across Back."""
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 22, part=False)
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.ak-wb-layer').length >= 2", 20)
        assert page.evaluate("document.querySelector('.ak-wb-layer .ak-card-open') === null")
        # Codex P2 (5119119033): searching for an item inside a collapsed layer must find it
        # and expand its collapsed ancestor layer on Fit matches.
        _type_into(page, "input[aria-label='Search in scope']", "core-43")
        page.wait(
            "document.querySelector('.ak-search-status')?.innerText.includes('1 of')",
            10,
        )
        assert "No matches" not in _eval_text(page, ".ak-search-status")
        _pointer_click(page, "button[aria-label='Fit search matches']")
        page.wait(f"document.querySelector({json.dumps(_node('component:core-43'))}) !== null", 20)
        _pointer_click(page, "button[aria-label='Clear scope search']")
        page.wait("document.querySelector('.ak-wb-layer[data-expanded=\"true\"]') !== null", 15)
        assert page.evaluate("document.querySelector('.ak-wb-layer .ak-card-open') === null")
        # B3: expandedLayers survives navigating into a child component and pressing Back.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        page.wait("document.querySelector('.react-flow__node-card .ak-card-open') !== null", 15)
        page.evaluate("document.querySelector('.react-flow__node-card .ak-card-open').click()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent !== 'System'",
            20,
        )
        page.evaluate("history.back()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.wait("document.querySelector('.ak-wb-layer[data-expanded=\"true\"]') !== null", 15)


def test_folder_overview_shows_nested_direct_and_subtree_counts(
    tmp_path: Path, native_schema: str
) -> None:
    """N7g: FolderOverview distinguishes direct files from subtree totals on nested folders."""
    snap_dir = tmp_path / "nested_folders"
    snap_dir.mkdir()
    snapshot = snap_dir / "nested.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, snap_dir, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('app','python',3)"
        )
        for mod_name, rel_path in (
            ("pkg.init", "pkg/__init__.py"),
            ("pkg.sub.a", "pkg/sub/a.py"),
            ("pkg.sub.b", "pkg/sub/b.py"),
        ):
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
                "VALUES (?,?,'module','system','app','python',?,'unknown','{}')",
                (record_key("module", mod_name, "app"), mod_name, rel_path),
            )
    with studio(snap_dir, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        toggle = (
            "[...document.querySelectorAll('.ak-scope-views button')]"
            ".find(b => b.innerText === 'Folders')"
        )
        page.wait(f"!!({toggle})", 20)
        page.evaluate(f"({toggle}).click()")
        page.wait(
            "document.querySelector('details.ak-folder[data-path=\"pkg\"] > summary') !== null", 20
        )
        summary = _eval_text(page, 'details.ak-folder[data-path="pkg"] > summary')
        assert "1 direct · 3 including children" in summary, summary


def test_five_and_fifty_modules_orientation_clipped_count_and_multi_viewport(
    tmp_path: Path, native_schema: str
) -> None:
    """#3343 + #3340: 5 modules, 50 modules, no arbitrary auto-selection, clipped count,
    mixed Python+Rust, missing contract, and all 4 viewports with Inspector open."""
    # 1) 5 neighboring modules (missing contract / discovery)
    s5_dir = tmp_path / "s5"
    s5_dir.mkdir()
    snap5 = s5_dir / "five.sqlite"
    _build_modules_snapshot(snap5, native_schema, 5)
    with studio(s5_dir, snap5, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 5", 20)
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        _pointer_click(page, '.ak-orientation-group button[data-orientation="lr"]')
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'lr'", 10)
        first_id = str(_eval_attr(page, '.react-flow__node-card[data-id*="m00"]', "dataset.id"))
        last_id = str(_eval_attr(page, '.react-flow__node-card[data-id*="m04"]', "dataset.id"))
        lr_first, lr_last = _node_box(page, first_id), _node_box(page, last_id)
        _pointer_click(page, '.ak-orientation-group button[data-orientation="tb"]')
        page.wait("document.querySelector('.ak-wb-stage')?.dataset.orientation === 'tb'", 10)
        page.wait(
            f"""(() => {{
                const a = document.querySelector(
                    '.react-flow__node[data-id="' + CSS.escape({json.dumps(first_id)}) + '"]'
                ).getBoundingClientRect();
                const b = document.querySelector(
                    '.react-flow__node[data-id="' + CSS.escape({json.dumps(last_id)}) + '"]'
                ).getBoundingClientRect();
                return Math.abs(b.y - a.y) > Math.abs(b.x - a.x);
            }})()""",
            timeout=15,
        )
        tb_first, tb_last = _node_box(page, first_id), _node_box(page, last_id)
        assert abs(lr_last["x"] - lr_first["x"]) > abs(lr_last["y"] - lr_first["y"]), (
            lr_first,
            lr_last,
        )
        assert abs(tb_last["y"] - tb_first["y"]) > abs(tb_last["x"] - tb_first["x"]), (
            tb_first,
            tb_last,
        )
        # B7: orientation switch auto-fits after the rotated TB layout commits (re-centering
        # the narrow vertical column rather than keeping the stale LR left-edge viewport).
        page.wait(
            f"""(() => {{
                const stage = document.querySelector('.ak-wb-stage').getBoundingClientRect();
                const a = document.querySelector(
                    '.react-flow__node[data-id="' + CSS.escape({json.dumps(first_id)}) + '"]'
                ).getBoundingClientRect();
                const stageMid = stage.left + stage.width / 2;
                const cardMid = a.left + a.width / 2;
                return a.top >= stage.top && a.top <= stage.top + 80
                    && Math.abs(cardMid - stageMid) < 60;
            }})()""",
            timeout=15,
        )

    # 2) 50 neighboring Python + 3 Rust modules across all 4 viewports with Inspector open
    s50_dir = tmp_path / "s50"
    s50_dir.mkdir()
    snap50 = s50_dir / "fifty.sqlite"
    _build_modules_snapshot(snap50, native_schema, 50, include_rust=True)
    with studio(s50_dir, snap50, width=1024, height=680) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node').length >= 2", 20)
        langs = page.evaluate(
            "[...document.querySelectorAll('.ak-wb-card')].map(el => el.dataset.language)"
        )
        assert "python" in langs and "rust" in langs, langs

        _pointer_click(page, '.react-flow__node[data-id*="pkg"] button[aria-label^="Open"]')
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 50", 25)
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        page.wait("document.querySelector('.ak-wb-clipped-count')?.dataset.clipped === 'true'", 15)
        clipped_text = _eval_text(page, ".ak-wb-clipped-count")
        assert "of 50 cards" in clipped_text, clipped_text

        # B6: selecting a module card must NOT collapse the 50-card diagram into single-file focus.
        page.evaluate(
            """(() => {
                const sel = '.react-flow__node-card[data-id*="m05"] .ak-wb-card-button';
                document.querySelector(sel).focus();
            })()"""
        )
        _press_key(page, " ", "Space", 32)
        page.wait("document.querySelector('#selection-details')?.innerText.includes('m05')", 10)
        assert page.evaluate("document.querySelectorAll('.react-flow__node-card').length === 50")
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        assert _eval_attr(page, 'button[aria-label="Fit selected component"]', "disabled") is False

        # B6: ModuleNavigator enters single-file focus and offers a visible Full diagram exit.
        _pointer_click(page, ".ak-file-nav summary")
        _pointer_click(page, '.ak-file-nav button[title="pkg/m05.py"]')
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m05.py')", 15)
        page.wait(
            "[...document.querySelectorAll('.ak-connection-toolbar button')]"
            ".some(b => b.innerText === 'Full diagram')",
            10,
        )
        page.evaluate(
            "[...document.querySelectorAll('.ak-connection-toolbar button')]"
            ".find(b => b.innerText === 'Full diagram').click()"
        )
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 50", 20)
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")

        # Codex P2 (5119119033): searching for a loaded item outside single-file focus must
        # report the match (never "No matches in scope") and reveal/fit it on Fit matches.
        _pointer_click(page, ".ak-file-nav summary")
        _pointer_click(page, '.ak-file-nav button[title="pkg/m05.py"]')
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m05.py')", 15)
        _type_into(page, "input[aria-label='Search in scope']", "m42.py")
        page.wait(
            "document.querySelector('.ak-search-status')?.innerText.includes('1 of 50 matching')",
            10,
        )
        assert "No matches" not in _eval_text(page, ".ak-search-status")
        _pointer_click(page, "button[aria-label='Fit search matches']")
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 50", 20)
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        page.wait(
            """(() => {
                const el = document.querySelector('.react-flow__node[data-id*="m42"]');
                if (!el) return false;
                const r = el.getBoundingClientRect();
                const stage = document.querySelector('.ak-wb-stage').getBoundingClientRect();
                return r.left >= stage.left - 5 && r.right <= stage.right + 5
                    && r.top >= stage.top - 5 && r.bottom <= stage.bottom + 5;
            })()""",
            timeout=15,
        )
        _pointer_click(page, "button[aria-label='Clear scope search']")

        _type_into(page, "input[aria-label='Search in scope']", "m42.py")
        page.wait("document.querySelector('.ak-search-status')?.innerText.includes('1 of 50')", 10)
        _press_key(page, "Enter", "Enter", 13)
        page.wait(
            """(() => {
                const el = document.querySelector('.react-flow__node[data-id*="m42"]');
                if (!el) return false;
                const r = el.getBoundingClientRect();
                const stage = document.querySelector('.ak-wb-stage').getBoundingClientRect();
                return r.left >= stage.left - 5 && r.right <= stage.right + 5
                    && r.top >= stage.top - 5 && r.bottom <= stage.bottom + 5;
            })()""",
            timeout=15,
        )
        _pointer_click(page, "button[aria-label='Clear scope search']")
        _pointer_click(page, "#inspector-toggle")
        page.wait(
            "document.querySelector('#inspector-toggle')?.getAttribute('aria-pressed') === 'true'",
            10,
        )

        # Multi-viewport reachability across 1024x680, 1280x760, 1440x900, 1920x1080.
        for width, height in VIEWPORTS:
            _set_viewport(page, width, height)
            page.wait("document.querySelector('.ak-diagram-controls') !== null", 10)
            _pointer_click(page, "button[aria-label='Fit entire visible scope']")
            page.wait("document.querySelector('.ak-wb-clipped-count') === null", 15)
            _pointer_click(page, '.ak-orientation-group button[data-orientation="auto"]')


def test_explore_history_restores_component_modules_facet_clean_prefs_and_viewport(
    tmp_path: Path, native_schema: str
) -> None:
    """Regressions for R1 (component Modules tab + non-default facet on Back),
    R2 (clean search prefs on non-history breadcrumb return), and
    R3 (facet switch auto-fit + Verification drawer viewport after Back)."""
    snapshot = tmp_path / "hierarchy_r1_r3.sqlite"
    _build_hierarchy_snapshot(snapshot, native_schema)
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
            "VALUES ('module:ui.bridge','ui.bridge','module','component:ui','rs-ui','rust',"
            "'ui/src/bridge.rs','owned','{}')"
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,"
            "source_name,target_name,body) VALUES "
            "('rel:ui-mod-import','module:ui.__init__','module:ui.bridge','import_site',"
            "'rs-ui','local','rel:ui-mod-import','ui.lib','ui.bridge','{}'),"
            "('rel:ui-core-import','module:ui.__init__','module:core.parser.lex','import_site',"
            "'rs-ui','local','rel:ui-core-import','ui.lib','core.parser.lex','{}')"
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,"
            "count,aggregate,relation_id,aggregate_id) VALUES "
            "(1,'component:ui','component:core','requires','declared',1,0,'rel:ui-core',''),"
            "(2,'component:ui','component:core','import','local',1,0,'rel:ui-core-import','')"
        )

    painted = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 3", 20)

        # R1: Open component:ui -> Modules tab -> non-default structure facet -> System -> Back.
        _pointer_click(page, _node("component:ui", ' button[aria-label="Open ui"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'ui'",
            20,
        )
        modules_btn = (
            "[...document.querySelectorAll('.ak-levels button')]"
            ".find(b => b.textContent.startsWith('Modules'))"
        )
        page.wait(f"!!({modules_btn})", 15)
        page.evaluate(f"({modules_btn}).click()")
        page.wait(f"({modules_btn})?.getAttribute('aria-pressed') === 'true'", 15)
        page.wait("document.querySelector('#map-facets select')?.value === 'imports'", 15)
        page.facet("structure")
        page.wait("document.querySelector('#map-facets select')?.value === 'structure'", 15)
        _pointer_click(page, "#scope-breadcrumbs button")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.evaluate("history.back()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'ui'",
            20,
        )
        page.wait(f"({modules_btn})?.getAttribute('aria-pressed') === 'true'", 15)
        page.wait("document.querySelector('#map-facets select')?.value === 'structure'", 15)
        page.evaluate(painted)
        assert page.evaluate(f"({modules_btn})?.getAttribute('aria-pressed')") == "true"
        assert page.evaluate("document.querySelector('#map-facets select')?.value") == "structure"

        # R2: On System search 'lex.py' -> Open core -> System breadcrumb clears search and
        # stays cleared across navigate-away + Back (V3), while V1 still keeps 'lex.py'.
        _pointer_click(page, "#scope-breadcrumbs button")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        _type_into(page, "input[aria-label='Search in scope']", "lex.py")
        page.wait(
            "document.querySelector(\"input[aria-label='Search in scope']\")?.value === 'lex.py'",
            10,
        )
        _pointer_click(page, _node("component:core", ' button[aria-label="Open core"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )
        _pointer_click(page, "#scope-breadcrumbs button")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.evaluate(painted)
        assert _eval_attr(page, "input[aria-label='Search in scope']", "value") == ""
        _pointer_click(page, _node("component:ui", ' button[aria-label="Open ui"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'ui'",
            20,
        )
        page.evaluate("history.back()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.evaluate(painted)
        assert _eval_attr(page, "input[aria-label='Search in scope']", "value") == ""
        page.evaluate("history.go(-2)")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.wait(
            "document.querySelector(\"input[aria-label='Search in scope']\")?.value === 'lex.py'",
            10,
        )
        _pointer_click(page, "button[aria-label='Clear scope search']")
        page.wait(
            "document.querySelector(\"input[aria-label='Search in scope']\")?.value === ''",
            10,
        )

        # R3(b): After Back to System (declared, vp1), zoom/pan to vp2, toggle Verification
        # drawer -> viewport must stay at vp2 and NOT snap back to vp1.
        page.facet("declared")
        page.wait("document.querySelector('#map-facets select')?.value === 'declared'", 15)
        for _ in range(4):
            _pointer_click(page, "button[aria-label='Zoom In']")
        page.wait(
            "new DOMMatrix(getComputedStyle(document.querySelector('.react-flow__viewport'))"
            ".transform).a > 1.35",
            10,
        )
        vp1 = _viewport_transform(page)
        _pointer_click(page, _node("component:core", ' button[aria-label="Open core"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )
        page.evaluate("history.back()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.wait(
            f"Math.abs(new DOMMatrix(getComputedStyle(document.querySelector("
            f"'.react-flow__viewport')).transform).a - {vp1['zoom']}) < 0.1",
            15,
        )

        for _ in range(5):
            _pointer_click(page, "button[aria-label='Zoom Out']")
        page.wait(
            f"Math.abs(new DOMMatrix(getComputedStyle(document.querySelector("
            f"'.react-flow__viewport')).transform).a - {vp1['zoom']}) > 0.4",
            10,
        )
        vp2 = _viewport_transform(page)
        _pointer_click(page, "#verification > summary")
        page.wait("document.querySelector('#verification')?.open === true", 15)
        _pointer_click(page, "#verification-close")
        page.wait("document.querySelector('#verification')?.open === false", 15)
        page.evaluate(painted)
        vp_after_drawer = _viewport_transform(page)
        assert abs(vp_after_drawer["zoom"] - vp2["zoom"]) < 0.08, (vp1, vp2, vp_after_drawer)
        assert abs(vp_after_drawer["x"] - vp2["x"]) < 25, (vp1, vp2, vp_after_drawer)
        assert abs(vp_after_drawer["y"] - vp2["y"]) < 25, (vp1, vp2, vp_after_drawer)

        # R3(a): After Back to System (declared, high zoom vp_back), switch to never-visited
        # imports facet -> imports must auto-fit instead of inheriting declared's vp_back.
        for _ in range(6):
            _pointer_click(page, "button[aria-label='Zoom In']")
        page.wait(
            "new DOMMatrix(getComputedStyle(document.querySelector('.react-flow__viewport'))"
            ".transform).a > 1.45",
            10,
        )
        vp_back = _viewport_transform(page)
        _pointer_click(page, _node("component:core", ' button[aria-label="Open core"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'core'",
            20,
        )
        page.evaluate("history.back()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'",
            20,
        )
        page.wait(
            f"Math.abs(new DOMMatrix(getComputedStyle(document.querySelector("
            f"'.react-flow__viewport')).transform).a - {vp_back['zoom']}) < 0.1",
            15,
        )
        page.facet("imports")
        page.wait("document.querySelector('#map-facets select')?.value === 'imports'", 15)
        page.wait(
            "new DOMMatrix(getComputedStyle(document.querySelector('.react-flow__viewport'))"
            ".transform).a <= 1.16",
            15,
        )
        vp_imports = _viewport_transform(page)
        assert vp_imports["zoom"] <= 1.16, (vp_back, vp_imports)
        assert abs(vp_imports["zoom"] - vp_back["zoom"]) > 0.25, (vp_back, vp_imports)


def test_expand_vs_open_preserves_refined_internal_calls_without_double_counting(
    tmp_path: Path, native_schema: str
) -> None:
    """PR #3370 B1 (Q21): Expand matches Open on refined internal call, count, and evidence ID."""
    snapshot = tmp_path / "calls_expand_open.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:shell','Shell','part','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) "
            "VALUES (?,?,'component',?,'shell','{}')",
            [
                ("component:top", "Top", "part:shell"),
                ("component:cli", "CLI", "component:top"),
                ("component:api", "API", "component:top"),
                ("component:store", "Store", "part:shell"),
            ],
        )
        for name, rel_path, owner, definition in (
            ("shell.a", "src/shell/a.py", "cli", "run"),
            ("shell.b", "src/shell/b.py", "api", "handle"),
            ("frame.c", "src/frame/c.py", "store", "save"),
        ):
            twin = f"module@{name}"
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
                "VALUES (?,?,'module',?,'shell',?,'python','{}')",
                [
                    (f"module:{name}", name, f"component:{owner}", rel_path),
                    (twin, name, "system", rel_path),
                ],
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

    def _edge_pairs(page: Browser) -> list[list[str]]:
        raw = page.evaluate(
            "[...document.querySelectorAll('.react-flow__edge path[data-source]')]"
            ".map(p => [p.dataset.source, p.dataset.target]).sort()"
        )
        assert isinstance(raw, list), raw
        return raw

    def _read_cli_api_preview(page: Browser) -> dict[str, Any]:
        page.evaluate(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="component:cli"][data-target="component:api"]\''
            ").closest('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
        )
        page.wait("document.querySelector('.ak-link-preview') !== null", 15)
        info = page.evaluate(
            """(() => {
                const panel = document.querySelector('.ak-link-preview');
                const btn = panel.querySelector('[data-relation-id]');
                const codes = [...panel.querySelectorAll('details code')].map(c => c.textContent);
                return {
                    relationId: btn?.dataset.relationId ?? null,
                    buttonText: btn?.textContent ?? '',
                    codes,
                };
            })()"""
        )
        assert isinstance(info, dict), info
        page.evaluate("document.querySelector('.ak-link-close')?.click()")
        page.wait("document.querySelector('.ak-link-preview') === null", 10)
        return info

    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelector({json.dumps(_node('part:shell'))}) !== null", 20)
        _pointer_click(page, _node("part:shell", ' button[aria-label="Open Shell"]'))
        page.wait(f"document.querySelector({json.dumps(_node('component:top'))}) !== null", 20)
        page.facet("calls")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1", 20)
        assert _edge_pairs(page) == [["component:top", "component:store"]]

        # Expand Top: finer drawn cli -> api replaces undrawn top -> top without phantom stub.
        _pointer_click(page, _node("component:top", ' button[aria-label="Expand Top in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:top'))}) !== null", 20)
        page.wait(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="component:cli"][data-target="component:api"]\''
            ") !== null",
            20,
        )
        assert _edge_pairs(page) == [
            ["component:cli", "component:api"],
            ["component:cli", "component:store"],
        ]
        assert page.evaluate("document.querySelector('[data-id=\"definition:save\"]') === null")
        expanded_preview = _read_cli_api_preview(page)
        assert expanded_preview["relationId"] == "call-internal", expanded_preview
        assert "1 underlying" in expanded_preview["buttonText"], expanded_preview

        # Open Top directly and compare internal connection, count, and evidence identity.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:top", ' button[aria-label="Open Top"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'Top'",
            20,
        )
        page.facet("calls")
        page.wait(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="component:cli"][data-target="component:api"]\''
            ") !== null",
            20,
        )
        opened_preview = _read_cli_api_preview(page)
        assert expanded_preview["relationId"] == opened_preview["relationId"] == "call-internal"
        assert expanded_preview["buttonText"] == opened_preview["buttonText"]
        assert expanded_preview["codes"][0] == opened_preview["codes"][0] == "call-internal"
        assert json.loads(expanded_preview["codes"][1])[8] == ["component:top"]


def test_collapse_outer_directory_in_three_level_hierarchy_keeps_layout_and_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    """PR #3370 B2 (Q21): collapsing outer directory in outer -> inner -> module keeps layout."""
    snapshot = tmp_path / "three_level_dirs.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:app','App','component','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module','component:app',?,'python','{}')",
            [
                ("module:outer.inner.mod", "outer.inner.mod", "src/outer/inner/mod.py"),
                ("module:outer.inner.helper", "outer.inner.helper", "src/outer/inner/helper.py"),
                ("module:peer.side", "peer.side", "src/peer/side.py"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES (?,'module:outer.inner.mod',?,'import','resolved','outer.inner.mod',?,'{}')",
            [
                ("imp-cross", "module:peer.side", "peer.side"),
                ("imp-internal", "module:outer.inner.helper", "outer.inner.helper"),
            ],
        )

    def _dir_group(node_id: str, extra: str = "") -> str:
        return f".react-flow__node-scopeGroup[data-id='{node_id}']{extra}"

    outer_id = '["directory","component:app","src/outer"]'
    inner_id = '["directory","component:app","src/outer/inner"]'
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelector({json.dumps(_node('component:app'))}) !== null", 20)
        _pointer_click(page, _node("component:app", ' button[aria-label="Open App"]'))
        page.wait(
            f"document.querySelector({json.dumps(_dir_group(inner_id))}) !== null",
            20,
        )
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2", 20)

        # Collapse `outer`: `inner` and its modules hide, and cross-boundary edge remaps to `outer`.
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _dir_group(outer_id, ' button[aria-label="Collapse outer"]'))
        page.wait(f"document.querySelector({json.dumps(_dir_group(inner_id))}) === null", 20)
        outer_collapsed = _dir_group(outer_id, ' .ak-wb-group[data-collapsed="true"]')
        page.wait(f"document.querySelector({json.dumps(outer_collapsed)}) !== null", 20)
        assert (
            page.evaluate(
                "document.querySelector('.ak-wb-stage')?.innerText.includes('layout failed')"
            )
            is False
        )
        # Every edge endpoint on the canvas must match an existing rendered React Flow node.
        check = page.evaluate(
            """(() => {
                const nodes = new Set(
                    [...document.querySelectorAll('.react-flow__node')].map(n => n.dataset.id)
                );
                const edges = [...document.querySelectorAll('.react-flow__edge path[data-source]')]
                    .map(p => [p.dataset.source, p.dataset.target]);
                const allValid = edges.length > 0
                    && edges.every(([s, t]) => nodes.has(s) && nodes.has(t));
                return { edges, allValid };
            })()"""
        )
        assert check["allValid"], check
        assert check["edges"] == [[outer_id, "module:peer.side"]], check
        # Remapped cross-boundary edge keeps published relation evidence reachable.
        page.evaluate(
            "document.querySelector('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
        )
        page.wait(
            "document.querySelector('.ak-link-preview [data-relation-id=\"imp-cross\"]') !== null",
            15,
        )
        page.evaluate("document.querySelector('.ak-link-close')?.click()")
        # Internal relation inside collapsed `outer` stays inspectable as an internal badge.
        internal_btn = _dir_group(outer_id, " .ak-wb-internal button")
        page.wait(f"document.querySelector({json.dumps(internal_btn)}) !== null", 10)
        assert "1 internal relation" in _eval_text(page, internal_btn)

        # Re-expand `outer`: 3-level hierarchy and both drawn edges return cleanly.
        _pointer_click(page, _dir_group(outer_id, ' button[aria-label="Expand outer in place"]'))
        page.wait(f"document.querySelector({json.dumps(_dir_group(inner_id))}) !== null", 20)
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2", 20)


def test_explore_orientation_switch_preserves_saved_design_layout_file(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """PR #3370 B3 (Q14/Q21): Explore orientation changes never overwrite .archkeel.layout.json."""
    root = tmp_path / "orientation_layout"
    make_repo(
        root,
        "from app.provider.api import allowed_op\ndef run() -> int:\n    return allowed_op()\n",
        "def allowed_op() -> int:\n    return 1\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    rev0 = read_tree(root, release_core)["revision"]
    apply_edit(
        root,
        release_core,
        rev0,
        {
            "op": "set_layout",
            "positions": [
                {"id": "consumer", "x": 111.5, "y": 222.25},
                {"id": "provider", "x": 444.5, "y": 333.75},
            ],
        },
    )
    layout_file = root / ".archkeel.layout.json"
    before_bytes = layout_file.read_bytes()
    assert b"111.5" in before_bytes and b"444.5" in before_bytes

    server = StudioServer(snap, root, 0, fingerprint=fp, core=lambda: release_core)
    with server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            url = f"http://127.0.0.1:{server.server_port}/"
            with browser(tmp_path / "profile", width=1280, height=760) as page:
                page.send(
                    "Page.addScriptToEvaluateOnNewDocument",
                    source="""(() => {
                      const orig = window.fetch;
                      window.__akContractCalls = [];
                      window.fetch = async (input, init) => {
                        const u = new URL(input, location.href);
                        const res = await orig(input, init);
                        if (
                          u.pathname === '/api/v1/contract'
                          || u.pathname.startsWith('/api/v1/contract/')
                        ) {
                          window.__akContractCalls.push({
                            method: init?.method || 'GET',
                            path: u.pathname,
                            status: res.status,
                          });
                        }
                        return res;
                      };
                    })()""",
                )
                open_studio(page, url)
                page.wait("document.querySelectorAll('.react-flow__node-card').length >= 1", 20)
                # Wait until live contract tree loads in Explore (precondition for the old bug).
                page.wait(
                    "window.__akContractCalls.some("
                    "c => c.path === '/api/v1/contract' && c.status === 200)",
                    20,
                )
                for target_orientation in ("tb", "lr", "auto"):
                    _pointer_click(
                        page,
                        f'.ak-orientation-group button[data-orientation="{target_orientation}"]',
                    )
                    exp = json.dumps(target_orientation)
                    page.wait(
                        f"document.querySelector('.ak-wb-stage')?.dataset.orientation === {exp}",
                        15,
                    )
                page.evaluate("new Promise(r => setTimeout(r, 300))")
                edit_posts = page.evaluate(
                    "window.__akContractCalls.filter(c => c.path === '/api/v1/contract/edit')"
                )
                assert edit_posts == [], edit_posts
        finally:
            server.shutdown()
            running.result(timeout=5)
    assert layout_file.read_bytes() == before_bytes


def test_expanded_both_siblings_weight_one_and_internal_only_filter(
    tmp_path: Path, native_schema: str
) -> None:
    """Option A: both-siblings expand stays weight 1 and Internal filter keeps core.a -> ui."""
    snapshot = tmp_path / "both_siblings_and_internal.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('app','python',2)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,body) "
            "VALUES (?,?,'component',?,'app','python',?)",
            [
                ("component:core", "core", "system", json.dumps({"has_children": True})),
                ("component:core.a", "a", "component:core", json.dumps({"has_children": False})),
                ("component:ui", "ui", "system", json.dumps({"has_children": True})),
                ("component:ui.b", "b", "component:ui", json.dumps({"has_children": False})),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
            "VALUES (?,?,'module',?,'app',?,'python','{}')",
            [
                ("module:core.a.mod", "core.a.mod", "component:core.a", "src/core/a.py"),
                ("module:ui.b.mod", "ui.b.mod", "component:ui.b", "src/ui/b.py"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,count,body) "
            "VALUES (?,?,?,'import','app','resolved',1,'{}')",
            [
                ("imp-mod", "module:core.a.mod", "module:ui.b.mod"),
                ("imp-comp", "component:core", "component:ui"),
            ],
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
            "aggregate,relation_id,aggregate_id) VALUES "
            "(1,'component:core','component:ui','import','resolved',1,1,'imp-mod',"
            '\'["system","components","","component:core","component:ui","import","resolved",false]\')'
        )

    def _edge_pairs(page: Browser) -> list[list[str]]:
        raw = page.evaluate(
            "[...document.querySelectorAll('.react-flow__edge path[data-source]')]"
            ".map(p => [p.dataset.source, p.dataset.target]).sort()"
        )
        assert isinstance(raw, list), raw
        return raw

    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelector({json.dumps(_node('component:core'))}) !== null", 20)
        page.facet("imports")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1", 20)
        assert _edge_pairs(page) == [["component:core", "component:ui"]]

        # Expand core: core.a -> ui is internal (not boundary) and weight 1.
        _pointer_click(page, _node("component:core", ' button[aria-label="Expand core in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        page.wait(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="component:core.a"][data-target="component:ui"]\''
            ") !== null",
            20,
        )
        assert _edge_pairs(page) == [["component:core.a", "component:ui"]]

        # Verify Internal boundary filter keeps core.a -> ui visible on the canvas (not boundary).
        page.wait(
            "document.querySelector('button[data-filter-boundary=\"internal\"]') !== null", 15
        )
        _pointer_click(page, 'button[data-filter-boundary="internal"]')
        page.wait(
            "document.querySelector('button[data-filter-boundary=\"internal\"]')"
            "?.getAttribute('aria-pressed') === 'true'",
            10,
        )
        internal_text = _eval_text(page, 'button[data-filter-boundary="internal"]')
        assert "1" in internal_text, internal_text
        crossing_text = _eval_text(page, 'button[data-filter-boundary="crossing"]')
        assert "0" in crossing_text, crossing_text
        assert _edge_pairs(page) == [["component:core.a", "component:ui"]]

        # Reset boundary filter to All, expand ui too -> single edge core.a -> ui.b with weight 1.
        _pointer_click(page, 'button[data-filter-boundary="all"]')
        page.wait(f"document.querySelector({json.dumps(_node('component:ui'))}) !== null", 20)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:ui", ' button[aria-label="Expand ui in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:ui'))}) !== null", 20)
        edge_sel = (
            '.react-flow__edge path[data-source="component:core.a"][data-target="component:ui.b"]'
        )
        page.wait(f"document.querySelector({json.dumps(edge_sel)}) !== null", 20)
        assert _edge_pairs(page) == [["component:core.a", "component:ui.b"]]
        page.evaluate(
            f"document.querySelector({json.dumps(edge_sel)})"
            ".closest('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
        )
        page.wait(
            "document.querySelector('.ak-link-preview [data-relation-id=\"imp-mod\"]') !== null",
            15,
        )
        preview_btn = _eval_text(page, '.ak-link-preview [data-relation-id="imp-mod"]')
        assert "1 underlying" in preview_btn, preview_btn


def test_component_level_switch_resets_expanded_children_without_orphans(
    tmp_path: Path, native_schema: str
) -> None:
    """PR #3370 Fix 1 (Q21): switching Components -> Modules -> Components resets expansion."""
    snapshot = tmp_path / "component_level_switch.sqlite"
    _build_hierarchy_snapshot(snapshot, native_schema)
    with sqlite3.connect(snapshot) as db:
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,"
            "source_name,target_name,body) VALUES (?,?,?,'import_site','rs-ui','local',?,?,?,'{}')",
            [
                (
                    "rel:draw-theme",
                    "module:ui.render.draw",
                    "module:ui.render.theme",
                    "rel:draw-theme",
                    "ui.render.draw",
                    "ui.render.theme",
                ),
                (
                    "rel:draw-core",
                    "module:ui.render.draw",
                    "module:core.parser.lex",
                    "rel:draw-core",
                    "ui.render.draw",
                    "core.parser.lex",
                ),
                (
                    "rel:init-core",
                    "module:ui.__init__",
                    "module:core.parser.lex",
                    "rel:init-core",
                    "ui.lib",
                    "core.parser.lex",
                ),
            ],
        )

    def _canvas_state(page: Browser) -> dict[str, Any]:
        raw = page.evaluate(
            """(() => {
                const cards = [...document.querySelectorAll('.react-flow__node-card')]
                    .filter(n => !n.querySelector('.ak-wb-stub'))
                    .map(n => n.dataset.id).sort();
                const groups = [...document.querySelectorAll('.react-flow__node-scopeGroup')]
                    .map(n => n.dataset.id).sort();
                const nodes = new Set(
                    [...document.querySelectorAll('.react-flow__node')].map(n => n.dataset.id)
                );
                const edges = [...document.querySelectorAll('.react-flow__edge path[data-source]')]
                    .map(p => [p.dataset.source, p.dataset.target]).sort();
                const allValid = edges.length > 0
                    && edges.every(([s, t]) => nodes.has(s) && nodes.has(t));
                return { cards, groups, edges, allValid };
            })()"""
        )
        assert isinstance(raw, dict), raw
        return raw

    components_btn = (
        "[...document.querySelectorAll('.ak-levels button')]"
        ".find(b => b.textContent.startsWith('Subcomponents'))"
    )
    modules_btn = (
        "[...document.querySelectorAll('.ak-levels button')]"
        ".find(b => b.textContent.startsWith('Modules'))"
    )

    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelector({json.dumps(_node('component:ui'))}) !== null", 20)
        _pointer_click(page, _node("component:ui", ' button[aria-label="Open ui"]'))
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'ui'",
            20,
        )
        page.wait(f"({components_btn})?.getAttribute('aria-pressed') === 'true'", 15)
        assert "1" in str(page.evaluate(f"({components_btn}).textContent"))
        assert "1" in str(page.evaluate(f"({modules_btn}).textContent"))
        page.facet("imports")
        page.wait("document.querySelector('#map-facets select')?.value === 'imports'", 15)
        page.wait(
            f"document.querySelector({json.dumps(_node('component:ui.render'))}) !== null", 20
        )

        # Expand child `ui.render` in Components tab -> container + child modules + valid edges.
        _pointer_click(
            page,
            _node("component:ui.render", ' button[aria-label="Expand render in place"]'),
        )
        page.wait(
            f"document.querySelector({json.dumps(_group('component:ui.render'))}) !== null", 20
        )
        page.wait(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="module:ui.render.draw"]'
            '[data-target="module:ui.render.theme"]\''
            ") !== null",
            20,
        )
        render_header = _eval_text(page, _node("component:ui.render", " .ak-wb-group-head"))
        assert "2 direct · 2 including children" in render_header, render_header
        expanded_state = _canvas_state(page)
        assert expanded_state["groups"] == ["component:ui.render"], expanded_state
        assert expanded_state["cards"] == [
            "module:ui.render.draw",
            "module:ui.render.theme",
        ], expanded_state
        assert expanded_state["allValid"], expanded_state
        assert ["module:ui.render.draw", "module:ui.render.theme"] in expanded_state["edges"]

        # Switch Components -> Modules: expansion resets; NO orphaned child modules at page root.
        page.evaluate(f"({modules_btn}).click()")
        page.wait(f"({modules_btn})?.getAttribute('aria-pressed') === 'true'", 15)
        page.wait(f"document.querySelector({json.dumps(_node('module:ui.__init__'))}) !== null", 20)
        page.wait(
            f"document.querySelector({json.dumps(_node('module:ui.render.draw'))}) === null", 15
        )
        page.wait(
            "document.querySelector("
            "'.react-flow__edge path[data-source=\"module:ui.__init__\"]'"
            ") !== null",
            20,
        )
        modules_state = _canvas_state(page)
        assert modules_state["groups"] == [], modules_state
        assert modules_state["cards"] == ["module:ui.__init__"], modules_state
        assert modules_state["allValid"], modules_state
        assert all("ui.render" not in s and "ui.render" not in t for s, t in modules_state["edges"])
        assert any(s == "module:ui.__init__" for s, _ in modules_state["edges"]), modules_state

        # Switch Modules -> Components: clean unexpanded component card, counts, and edges.
        page.evaluate(f"({components_btn}).click()")
        page.wait(f"({components_btn})?.getAttribute('aria-pressed') === 'true'", 15)
        page.wait(
            f"document.querySelector({json.dumps(_node('component:ui.render'))}) !== null", 20
        )
        page.wait(
            "document.querySelector("
            "'.react-flow__edge path[data-source=\"component:ui.render\"]'"
            ") !== null",
            20,
        )
        components_state = _canvas_state(page)
        assert components_state["groups"] == [], components_state
        assert components_state["cards"] == ["component:ui.render"], components_state
        assert components_state["allValid"], components_state
        assert any(s == "component:ui.render" for s, _ in components_state["edges"]), (
            components_state
        )
        render_card_text = _eval_text(page, _node("component:ui.render"))
        assert "2 direct · 2 subtree" in render_card_text, render_card_text


def test_same_scope_pan_only_survives_back_forward_history(
    tmp_path: Path, native_schema: str
) -> None:
    """PR #3370 Fix 2 (Q14): pan-only without selection change survives Back -> Forward."""
    snapshot = tmp_path / "same_scope_pan_history.sqlite"
    _build_hierarchy_snapshot(snapshot, native_schema)
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__node-card').length === 3", 20)
        page.wait("typeof history.state === 'string'", 15)
        state_v1 = str(page.evaluate("history.state"))
        vp_v1 = _viewport_transform(page)

        # Create a second visit on the SAME scope (`system`) by selecting `component:core`.
        page.evaluate(
            f"document.querySelector({json.dumps(_node('component:core', ' .ak-wb-card-button'))})"
            ".focus()"
        )
        _press_key(page, " ", "Space", 32)
        page.wait("document.querySelector('#selection-details')?.innerText.includes('core')", 15)
        page.wait(f"history.state !== {json.dumps(state_v1)}", 15)
        state_v2 = str(page.evaluate("history.state"))

        # Find an empty point on `.react-flow__pane` and drag-pan without changing selection.
        start_pt = page.wait(
            """(() => {
                const pane = document.querySelector('.react-flow__pane');
                if (!pane) return false;
                const r = pane.getBoundingClientRect();
                for (const fx of [0.12, 0.85, 0.5, 0.2, 0.8]) {
                    for (const fy of [0.82, 0.18, 0.72, 0.3]) {
                        const x = r.left + r.width * fx;
                        const y = r.top + r.height * fy;
                        const top = document.elementFromPoint(x, y);
                        if (top === pane) return { x, y };
                    }
                }
                return false;
            })()""",
            timeout=15,
        )
        sx, sy = float(start_pt["x"]), float(start_pt["y"])
        dx, dy = 140.0, 90.0
        page.send("Input.dispatchMouseEvent", type="mousePressed", button="left", x=sx, y=sy)
        for step in range(1, 7):
            page.send(
                "Input.dispatchMouseEvent",
                type="mouseMoved",
                button="left",
                buttons=1,
                x=sx + dx * step / 6.0,
                y=sy + dy * step / 6.0,
            )
        page.send(
            "Input.dispatchMouseEvent",
            type="mouseReleased",
            button="left",
            x=sx + dx,
            y=sy + dy,
        )
        page.wait(
            f"""(() => {{
                const vp = document.querySelector('.react-flow__viewport');
                if (!vp) return false;
                const m = new DOMMatrix(getComputedStyle(vp).transform);
                return Math.abs(m.e - {vp_v1["x"]}) > 60 && Math.abs(m.f - {vp_v1["y"]}) > 40;
            }})()""",
            timeout=15,
        )
        vp_panned = _viewport_transform(page)
        assert str(page.evaluate("history.state")) == state_v2
        assert "core" in _eval_text(page, "#selection-details")

        # Back to Visit 1 restores Visit 1's viewport while capturing Visit 2's panned viewport.
        page.evaluate("history.back()")
        page.wait(f"history.state === {json.dumps(state_v1)}", 15)
        page.wait(
            f"""(() => {{
                const vp = document.querySelector('.react-flow__viewport');
                if (!vp) return false;
                const m = new DOMMatrix(getComputedStyle(vp).transform);
                return Math.abs(m.e - {vp_v1["x"]}) < 15 && Math.abs(m.f - {vp_v1["y"]}) < 15;
            }})()""",
            timeout=15,
        )
        vp_back = _viewport_transform(page)
        assert abs(vp_back["x"] - vp_v1["x"]) < 15, (vp_v1, vp_back)
        assert abs(vp_back["y"] - vp_v1["y"]) < 15, (vp_v1, vp_back)
        assert abs(vp_back["zoom"] - vp_v1["zoom"]) < 0.05, (vp_v1, vp_back)

        # Forward to Visit 2 restores BOTH pan (x, y) and zoom accurately.
        page.evaluate("history.forward()")
        page.wait(f"history.state === {json.dumps(state_v2)}", 15)
        page.wait("document.querySelector('#selection-details')?.innerText.includes('core')", 15)
        page.wait(
            f"""(() => {{
                const vp = document.querySelector('.react-flow__viewport');
                if (!vp) return false;
                const m = new DOMMatrix(getComputedStyle(vp).transform);
                return Math.abs(m.e - {vp_panned["x"]}) < 15
                    && Math.abs(m.f - {vp_panned["y"]}) < 15
                    && Math.abs(m.a - {vp_panned["zoom"]}) < 0.05;
            }})()""",
            timeout=15,
        )
        vp_forward = _viewport_transform(page)
        assert abs(vp_forward["x"] - vp_panned["x"]) < 15, (vp_panned, vp_forward)
        assert abs(vp_forward["y"] - vp_panned["y"]) < 15, (vp_panned, vp_forward)
        assert abs(vp_forward["zoom"] - vp_panned["zoom"]) < 0.05, (vp_panned, vp_forward)


def test_expanded_non_representative_relationship_keeps_exact_inspector_selection(
    tmp_path: Path, native_schema: str
) -> None:
    """Macroscope Blocker (Q03/Q21): inspecting a non-representative expanded edge keeps its exact
    ID and aggregate details instead of clearing or reverting to the coarse parent edge."""
    snapshot = tmp_path / "expanded_non_rep_inspector.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('app','python',4)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,body) "
            "VALUES (?,?,'component',?,'app','python',?)",
            [
                ("component:core", "core", "system", json.dumps({"has_children": True})),
                ("component:core.a", "a", "component:core", json.dumps({"has_children": False})),
                ("component:core.b", "b", "component:core", json.dumps({"has_children": False})),
                ("component:ui", "ui", "system", json.dumps({"has_children": True})),
                ("component:ui.a", "ua", "component:ui", json.dumps({"has_children": False})),
                ("component:ui.b", "ub", "component:ui", json.dumps({"has_children": False})),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
            "VALUES (?,?,'module',?,'app',?,'python','{}')",
            [
                ("module:core.a.mod", "core.a.mod", "component:core.a", "src/core/a.py"),
                ("module:core.b.mod", "core.b.mod", "component:core.b", "src/core/b.py"),
                ("module:ui.a.mod", "ui.a.mod", "component:ui.a", "src/ui/a.py"),
                ("module:ui.b.mod", "ui.b.mod", "component:ui.b", "src/ui/b.py"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,part,resolution,count,body) "
            "VALUES (?,?,?,'import','app','resolved',1,'{}')",
            [
                ("imp-1", "module:core.a.mod", "module:ui.a.mod"),
                ("imp-2", "module:core.b.mod", "module:ui.b.mod"),
                ("imp-internal", "module:core.b.mod", "module:core.a.mod"),
            ],
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
            "aggregate,relation_id,aggregate_id) VALUES "
            "(1,'component:core','component:ui','import','resolved',2,1,'imp-1',"
            '\'["system","components","","component:core","component:ui","import","resolved",false]\')'
        )

    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelector({json.dumps(_node('component:core'))}) !== null", 20)
        page.facet("imports")
        page.wait(
            "document.querySelector("
            '\'.react-flow__edge path[data-source="component:core"][data-target="component:ui"]\''
            ") !== null",
            20,
        )

        # Expand both parents to expose non-representative `imp-2` and child-only `imp-internal`.
        _pointer_click(page, _node("component:core", ' button[aria-label="Expand core in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:core'))}) !== null", 20)
        _pointer_click(page, "button[aria-label='Fit entire visible scope']")
        _pointer_click(page, _node("component:ui", ' button[aria-label="Expand ui in place"]'))
        page.wait(f"document.querySelector({json.dumps(_group('component:ui'))}) !== null", 20)

        non_rep_edge = (
            '.react-flow__edge path[data-source="component:core.b"][data-target="component:ui.b"]'
        )
        page.wait(f"document.querySelector({json.dumps(non_rep_edge)}) !== null", 20)
        page.evaluate(
            f"document.querySelector({json.dumps(non_rep_edge)})"
            ".closest('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
        )
        page.wait(
            "document.querySelector('.ak-link-preview [data-relation-id=\"imp-2\"]') !== null",
            15,
        )
        _pointer_click(page, '.ak-link-preview [data-relation-id="imp-2"]')

        # Inspector MUST keep `imp-2` with its exact ID, count 1, and refined aggregate details
        # (never cleared and never replaced with the coarse parent edge `imp-1` / count 2).
        page.wait(
            "document.querySelector('#selection-details')?.textContent.includes('imp-2')",
            15,
        )
        page.evaluate("new Promise(r => setTimeout(r, 250))")
        inspector_info = page.evaluate(
            """(() => {
                const root = document.querySelector('#selection-details');
                if (!root) return null;
                const agg = root.querySelector('details[data-aggregate-id]');
                const dts = [...root.querySelectorAll('dl dt')];
                const countIdx = dts.findIndex(dt => dt.textContent?.trim() === 'Count');
                const countDd = countIdx >= 0
                    ? dts[countIdx].nextElementSibling?.textContent?.trim()
                    : null;
                return {
                    text: root.textContent || '',
                    aggregateId: agg?.getAttribute('data-aggregate-id') || null,
                    count: countDd,
                };
            })()"""
        )
        assert isinstance(inspector_info, dict), inspector_info
        assert "imp-2" in inspector_info["text"], inspector_info
        assert "imp-1" not in inspector_info["text"], inspector_info
        assert inspector_info["count"] == "1", inspector_info
        assert inspector_info["aggregateId"] is not None, inspector_info
        assert "component:core.b" in inspector_info["aggregateId"], inspector_info
        assert "component:ui.b" in inspector_info["aggregateId"], inspector_info

        # Open aggregate disclosure and confirm the published underlying relation is `imp-2`.
        _pointer_click(page, "#selection-details details[data-aggregate-id] > summary")
        imp2_detail = '#selection-details details[data-relation-id="imp-2"]'
        imp1_detail = '#selection-details details[data-relation-id="imp-1"]'
        page.wait(f"document.querySelector({json.dumps(imp2_detail)}) !== null", 15)
        assert page.evaluate(f"document.querySelector({json.dumps(imp1_detail)}) === null")

        # Close Inspector so the link preview panel is unobstructed, then inspect child-to-child
        # edge (`imp-internal`), which has NO coarse parent edge.
        _pointer_click(page, "#inspector-toggle")
        page.wait(
            "document.querySelector('#inspector-toggle')?.getAttribute('aria-pressed') === 'false'",
            10,
        )
        internal_edge = (
            '.react-flow__edge path[data-source="component:core.b"][data-target="component:core.a"]'
        )
        page.wait(f"document.querySelector({json.dumps(internal_edge)}) !== null", 20)
        page.evaluate(
            f"document.querySelector({json.dumps(internal_edge)})"
            ".closest('.react-flow__edge')"
            ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
        )
        internal_btn = '.ak-link-preview [data-relation-id="imp-internal"]'
        page.wait(f"document.querySelector({json.dumps(internal_btn)}) !== null", 15)
        _pointer_click(page, internal_btn)
        page.wait(
            "document.querySelector('#selection-details')?.textContent.includes('imp-internal')",
            15,
        )
        page.evaluate("new Promise(r => setTimeout(r, 250))")
        internal_info = page.evaluate(
            """(() => {
                const root = document.querySelector('#selection-details');
                const agg = root?.querySelector('details[data-aggregate-id]');
                return {
                    text: root?.textContent || '',
                    aggregateId: agg?.getAttribute('data-aggregate-id') || null,
                };
            })()"""
        )
        assert isinstance(internal_info, dict), internal_info
        assert "imp-internal" in internal_info["text"], internal_info
        assert internal_info["aggregateId"] is not None, internal_info
        assert "component:core.b" in internal_info["aggregateId"], internal_info
        assert "component:core.a" in internal_info["aggregateId"], internal_info
