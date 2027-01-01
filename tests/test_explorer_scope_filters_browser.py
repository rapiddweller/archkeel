# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser proof for composable scope/relationship filters, hideTests, and hotspot sorting."""

from __future__ import annotations

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from corpus_support import commit_tree
from explorer_support import browser
from studio_dataset import _new_studio_store, open_studio, studio

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.records.rows import record_key


def _pointer_click(page, selector: str) -> None:
    """Click the center of `selector` with real CDP mouse events, proving nothing covers it."""
    point = page.wait(f"""(() => {{
        const el = document.querySelector({json.dumps(selector)});
        if (!el) return false;
        el.scrollIntoView({{ block: 'center', inline: 'center' }});
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) return false;
        const x = r.x + r.width / 2, y = r.y + r.height / 2;
        const top = document.elementFromPoint(x, y);
        return (el === top || el.contains(top)) && {{ x, y }};
    }})()""")
    for event_type in ("mousePressed", "mouseReleased"):
        page.send("Input.dispatchMouseEvent", type=event_type, button="left", clickCount=1, **point)


def _press_key(page, key: str, code: str, key_code: int) -> None:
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
        "Input.dispatchKeyEvent",
        type="keyUp",
        key=key,
        code=code,
        windowsVirtualKeyCode=key_code,
    )


def _discovery_filter_snapshot(tmp_path: Path, native_schema: str) -> Path:
    """Seed a Discovery snapshot with mixed line metrics, imports, calls, and test paths."""
    path = tmp_path / "discovery_filters.sqlite"
    part = "app"
    modules = [
        (
            "app.big",
            "api/big.py",
            0,
            {"physical_lines": {"count": 420, "level": "high", "lower_bound": True}},
        ),
        (
            "app.small",
            "api/small.py",
            0,
            {"physical_lines": {"count": 12, "level": "normal", "lower_bound": False}},
        ),
        ("app.unmeasured", "api/unmeasured.py", 0, {}),
        (
            "app.helper",
            "core/helper.py",
            0,
            {"physical_lines": {"count": 85, "level": "warning", "lower_bound": False}},
        ),
        (
            "tests.test_big",
            "tests/test_big.py",
            1,
            {"physical_lines": {"count": 40, "level": "normal", "lower_bound": False}},
        ),
    ]
    ids = {name: record_key("module", name, part) for name, _, _, _ in modules}
    fn_big = record_key("definition", "fn-big", part)
    fn_helper = record_key("definition", "fn-helper", part)
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python','complete',5,2,1,2,1,3)"
        )
        for loc_id, (_, file_path, _, _) in enumerate(modules, 1):
            db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc_id, file_path))
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
                (loc_id, location_reference(file_path, 1), loc_id),
            )
        for loc_id, (name, file_path, is_test, body) in enumerate(modules, 1):
            db.execute(
                "INSERT INTO element"
                "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
                "VALUES (?,?,'module','system','app','python',?,?,'unknown',?,?)",
                (ids[name], name, file_path, loc_id, is_test, json.dumps(body)),
            )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
            "VALUES (?,?,'function',?,'app','python',?,?)",
            [
                (
                    fn_big,
                    "app.big.run",
                    ids["app.big"],
                    "fn-big",
                    json.dumps({"module": "app.big"}),
                ),
                (
                    fn_helper,
                    "app.helper.help",
                    ids["app.helper"],
                    "fn-helper",
                    json.dumps({"module": "app.helper"}),
                ),
            ],
        )
        import_edges = [
            ("imp-1", "app.big", "app.helper"),
            ("imp-2", "app.small", "app.big"),
            ("imp-test", "tests.test_big", "app.big"),
        ]
        for fact_id, src, dst in import_edges:
            rel_id = f'relation:import_site:["app","{fact_id}"]'
            db.execute(
                "INSERT INTO relation"
                "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
                "VALUES (?,?,?,'import_site','app','local',?,?,?,?)",
                (
                    rel_id,
                    ids[src],
                    ids[dst],
                    fact_id,
                    src,
                    dst,
                    json.dumps(
                        {"source_module": src, "target_module": dst, "evidence_class": "FACT"}
                    ),
                ),
            )
        call_id = 'relation:call:["app","call-1"]'
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,?,'call','app','resolved','call-1','app.big.run','app.helper.help',?)",
            (
                call_id,
                fn_big,
                fn_helper,
                json.dumps(
                    {
                        "source_module": "app.big",
                        "target_definition_id": "fn-helper",
                        "expression": "help()",
                        "targets": ["app.helper.help"],
                        "status": "resolved",
                        "candidates_truncated": False,
                        "candidates": ["app.helper.help"],
                    }
                ),
            ),
        )
        roots = [
            (call_id, "app.big", "app.helper", "call", "resolved", "app.helper.help"),
            *[
                (f'relation:import_site:["app","{fid}"]', src, dst, "import_site", "local", dst)
                for fid, src, dst in import_edges
            ],
        ]
        for seq, (rel_id, src, dst, kind, resolution, target_name) in enumerate(roots):
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (?,?,?,?,?,1,1,?,?,'observed_static',?)",
                (
                    seq,
                    ids[src],
                    ids[dst],
                    kind,
                    resolution,
                    rel_id,
                    json.dumps(
                        ["system", "components", "", ids[src], ids[dst], kind, resolution, False],
                        separators=(",", ":"),
                    ),
                    target_name,
                ),
            )
    return path


def _build_verification_violation_project(root: Path) -> None:
    """Write a minimal three-component Python project with one unauthorized alpha -> beta import."""
    files: dict[str, str] = {
        "archkeel.toml": (
            '[scan]\nlanguage = "python"\nnamespace = "verif_sort"\nroots = ["verif_sort"]\n'
        ),
        "README.md": "# verif-sort\n",
        ".archkeel.json": json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "verif-sort",
                "responsibilities": ["Top-level system."],
                "rules": [
                    {
                        "id": "REQUIRES",
                        "kind": "complete_requires",
                        "rationale": "Every cross-component import must be declared.",
                        "provenance": ["README.md"],
                        "decided_by": "architect",
                    }
                ],
            }
        ),
        "verif_sort/__init__.py": "",
        "verif_sort/alpha/.archkeel.json": json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "alpha",
                "responsibilities": ["Alpha component."],
            }
        ),
        "verif_sort/alpha/__init__.py": "",
        "verif_sort/alpha/a.py": "from verif_sort.beta.b import VALUE\n\nUSED = VALUE\n",
        "verif_sort/beta/.archkeel.json": json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "beta",
                "responsibilities": ["Beta component."],
            }
        ),
        "verif_sort/beta/__init__.py": "",
        "verif_sort/beta/b.py": "VALUE = 1\n",
        "verif_sort/gamma/.archkeel.json": json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "gamma",
                "responsibilities": ["Gamma component."],
            }
        ),
        "verif_sort/gamma/__init__.py": "",
        "verif_sort/gamma/g.py": "OTHER = 2\n",
    }
    for rel, content in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
    commit_tree(root)


def test_composable_filters_empty_states_hide_tests_and_hotspot_sorting(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = _discovery_filter_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)

        # 1. Verify Distance control explicitly marks multi-hop unavailable (never faked).
        page.wait("!!document.querySelector('.ak-filter-bar')")
        direct_pressed = page.evaluate(
            "document.querySelector('[data-filter-distance=\"direct\"]')"
            ".getAttribute('aria-pressed')"
        )
        assert direct_pressed == "true"
        assert (
            page.evaluate("document.querySelector('[data-filter-distance=\"multi_hop\"]').disabled")
            is True
        )
        multi_avail = page.evaluate(
            "document.querySelector('[data-filter-distance=\"multi_hop\"]').dataset.availability"
        )
        assert multi_avail == "unavailable"

        # 2. Verify Imports and Calls stay distinct; Boundary filter triggers explicit empty state
        #    with hidden count and one-click Reset filters.
        assert page.evaluate(
            "document.querySelector('[data-filter-kind=\"imports\"]').innerText"
        ).startswith("Imports")
        assert page.evaluate(
            "document.querySelector('[data-filter-kind=\"calls\"]').innerText"
        ).startswith("Calls")

        _pointer_click(page, '[data-filter-boundary="crossing"]')
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'filtered_out'"
        )
        notice_text = page.evaluate("document.querySelector('.ak-empty-notice').innerText")
        assert "hidden by active filters" in notice_text.lower()
        assert "Boundary: Crossing & external" in notice_text

        # Keyboard-only reset via Enter on the continuation button restores relationships.
        page.evaluate(
            "document.querySelector('.ak-empty-action[data-empty-action=\"reset_filters\"]').focus()"
        )
        _press_key(page, "Enter", "Enter", 13)
        page.wait("!document.querySelector('.ak-empty-notice')")
        all_pressed = page.evaluate(
            "document.querySelector('[data-filter-boundary=\"all\"]').getAttribute('aria-pressed')"
        )
        assert all_pressed == "true"

        # 3. Switch to List / Cards view; test hotspot sorting with missing metrics sorted LAST
        #    in both desc and asc order (never coerced to 0), plus non-color-only badges.
        page.evaluate("""(() => {
            const btn = [...document.querySelectorAll('.ak-scope-views button')]
              .find(b => b.innerText === 'Cards' || b.innerText.startsWith('List'));
            btn.click();
        })()""")
        page.wait("!!document.querySelector('select[aria-label=\"Sort list by\"]')")
        page.evaluate("""(() => {
            const select = document.querySelector('select[aria-label="Sort list by"]');
            select.value = 'lines';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait("document.querySelectorAll('.ak-metric-badge').length === 4")

        rows_js = "[...document.querySelectorAll('.ak-inventory-section li[data-id]')]"
        api_rows_js = (
            "[...document.querySelectorAll('section[aria-label=\"Directory api\"] li[data-id]')]"
        )
        desc_order = page.evaluate(f"{api_rows_js}.map(li => li.dataset.id)")
        assert desc_order[0].endswith('["app","app.big"]')
        assert desc_order[1].endswith('["app","app.small"]')
        assert desc_order[2].endswith('["app","app.unmeasured"]')

        # Keyboard Space toggles sort direction: ascending keeps unmeasured LAST (never 0).
        page.evaluate("document.querySelector('.ak-sort-dir').focus()")
        _press_key(page, " ", "Space", 32)
        page.wait("document.querySelector('.ak-sort-dir').getAttribute('aria-pressed') === 'false'")
        asc_order = page.evaluate(f"{api_rows_js}.map(li => li.dataset.id)")
        assert asc_order[0].endswith('["app","app.small"]')
        assert asc_order[1].endswith('["app","app.big"]')
        assert asc_order[2].endswith('["app","app.unmeasured"]')

        # Verify non-color-only badges: indicator + lower bound + unavailable text label.
        badges = page.evaluate("""
            [...document.querySelectorAll('.ak-metric-badge')].map(el => ({
                text: el.innerText,
                kind: el.dataset.metricKind,
                avail: el.dataset.availability,
            }))
        """)
        assert any(
            b["kind"] == "indicator" and b["avail"] == "lower_bound" and "≥420" in b["text"]
            for b in badges
        )
        assert any(b["avail"] == "unavailable" and "Unknown" in b["text"] for b in badges)

        # 4. Search empty state in list view + one-click Reset filters.
        page.evaluate("""(() => {
            const input = document.querySelector('.ak-inventory input[type="search"]');
            const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
            desc.set.call(input, 'no_such_module_xyz');
            input.dispatchEvent(new Event('input', { bubbles: true }));
        })()""")
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'filtered_out'"
        )
        _pointer_click(page, '.ak-empty-action[data-empty-action="reset_filters"]')
        page.wait(f"{rows_js}.length === 4")

        # 5. Select a production file, test Direction controls (Incoming/Outgoing/Both/All),
        #    then toggle Show tests ON and OFF: current selection MUST stay preserved!
        big_id = page.evaluate(
            f"{rows_js}.find(li => li.dataset.id.includes('app.big')).dataset.id"
        )
        _pointer_click(
            page,
            f".ak-inventory-section li[data-id={json.dumps(big_id)}] .ak-inventory-item",
        )
        details_js = "document.querySelector('#selection-details')?.innerText || ''"
        page.wait("document.querySelector('#selection-details')?.innerText.includes('big')")
        # With an item selected, Incoming/Outgoing/Both direction controls become enabled.
        page.wait("document.querySelector('[data-filter-direction=\"in\"]').disabled === false")
        _pointer_click(page, '[data-filter-direction="in"]')
        page.wait(
            "document.querySelector('[data-filter-direction=\"in\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )
        _pointer_click(page, '[data-filter-direction="all"]')
        page.wait(
            "document.querySelector('[data-filter-direction=\"all\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )
        test_box = 'label.studio-control[data-code-scope] input[type="checkbox"]'
        _pointer_click(page, test_box)
        page.wait(f"document.querySelector({json.dumps(test_box)}).checked")
        page.wait(f"{rows_js}.length === 5")
        assert "big" in page.evaluate(details_js)
        _pointer_click(page, test_box)
        page.wait(f"!document.querySelector({json.dumps(test_box)}).checked")
        page.wait(f"{rows_js}.length === 4")
        assert "big" in page.evaluate(details_js)


def test_verification_violation_sorting_distinguishes_binding_from_indicators(
    tmp_path: Path, release_core: Path
) -> None:
    project = tmp_path / "project"
    _build_verification_violation_project(project)
    store = current_store(
        ProjectRoot.of(project, "archkeel.toml"),
        release_core,
        discovery=False,
        code_layer=False,
        cache=tmp_path / "cache",
    )
    with (
        StudioServer(
            store.base_path,
            project,
            0,
            fingerprint=store.identity,
            core=lambda: release_core,
        ) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "chrome-verif", width=1280, height=760) as page:
                open_studio(page, f"http://127.0.0.1:{server.server_port}/")
                page.wait(
                    "document.querySelector('#verification-summary')?.innerText.includes('FAIL')"
                )
                # Open the root component so alpha, beta, gamma are listed as sibling subcomponents.
                root_node = ".react-flow__node[data-id='component:verif-sort']"
                if page.evaluate(f"!!document.querySelector({json.dumps(root_node)})"):
                    page.evaluate(
                        f"document.querySelector({json.dumps(root_node)})"
                        ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
                    )
                    page.wait(
                        "document.querySelector('#scope-breadcrumbs [aria-current]')"
                        "?.textContent === 'verif-sort'"
                    )
                page.evaluate("""(() => {
                    const btn = [...document.querySelectorAll('.ak-scope-views button')]
                      .find(b => b.innerText.startsWith('List'));
                    btn.click();
                })()""")
                page.wait("!!document.querySelector('select[aria-label=\"Sort list by\"]')")
                page.evaluate("""(() => {
                    const select = document.querySelector('select[aria-label="Sort list by"]');
                    select.value = 'violations';
                    select.dispatchEvent(new Event('change', { bubbles: true }));
                })()""")
                page.wait(
                    "document.querySelectorAll('.ak-metric-badge[data-metric-kind=\"violation\"]')"
                    ".length === 3"
                )

                rows_js = "[...document.querySelectorAll('.ak-inventory-section li[data-id]')]"
                order = page.evaluate(f"{rows_js}.map(li => li.dataset.id)")
                assert set(order[:2]) == {"component:alpha", "component:beta"}
                assert order[2] == "component:gamma"
                gamma_sel = '.ak-inventory-section li[data-id="component:gamma"] .ak-metric-badge'
                alpha_sel = '.ak-inventory-section li[data-id="component:alpha"] .ak-metric-badge'
                gamma_badge = page.evaluate(
                    f"document.querySelector({json.dumps(gamma_sel)}).innerText"
                )
                alpha_badge = page.evaluate(
                    f"document.querySelector({json.dumps(alpha_sel)}).innerText"
                )
                assert "Binding: Unavailable" in gamma_badge
                assert "Binding: ≥1 violating pair" in alpha_badge
                assert (
                    page.evaluate("document.querySelector('.ak-sort-note').dataset.metricKind")
                    == "violation"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)
