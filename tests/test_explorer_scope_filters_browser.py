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
from studio_dataset import _new_studio_store, layered_snapshot, open_studio, studio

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

        # 1. Verify Distance control explicitly marks multi-hop unavailable (never faked)
        #    and default unfiltered view NEVER shows a spurious "Filtered · N hidden" badge.
        page.wait("!!document.querySelector('.ak-filter-bar')")
        assert (
            page.evaluate("document.querySelector('.ak-filter-badge[data-state=\"filtered\"]')")
            is None
        )
        assert page.evaluate("document.querySelector('.ak-filter-reset')") is None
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

                # Direction sync check: selecting component:alpha in Imports and clicking
                # Incoming in FilterControls stays synced with header #neighbor-focus select.
                _pointer_click(
                    page,
                    '.ak-inventory-section li[data-id="component:alpha"] .ak-inventory-item',
                )
                page.wait(
                    "document.querySelector('[data-filter-direction=\"in\"]').disabled === false"
                )
                _pointer_click(page, '[data-filter-direction="in"]')
                page.wait("document.querySelector('#neighbor-focus select')?.value === 'in'")
                _pointer_click(page, '[data-filter-direction="all"]')
                page.wait("document.querySelector('#neighbor-focus select')?.value === 'all'")

                # Blocker 1 regression: switching to "All descendants" on structure then
                # opening a relationship facet (Imports) must keep FilterControls & MapDiagram.
                page.evaluate("""(() => {
                    const btn = [...document.querySelectorAll('.ak-scope-views button')]
                      .find(b => b.innerText === 'Diagram');
                    btn.click();
                })()""")
                page.wait("!!document.querySelector('.react-flow__node')")
                page.evaluate("""(() => {
                    const select = document.querySelector('#map-facets select');
                    select.value = 'structure';
                    select.dispatchEvent(new Event('change', { bubbles: true }));
                })()""")
                _pointer_click(
                    page,
                    ".studio-depth button[aria-pressed='false']",
                )
                page.wait(
                    "document.querySelector('.ak-inventory header strong')"
                    "?.textContent.includes('All descendants')"
                )
                page.evaluate("""(() => {
                    const select = document.querySelector('#map-facets select');
                    select.value = 'imports';
                    select.dispatchEvent(new Event('change', { bubbles: true }));
                })()""")
                page.wait("!!document.querySelector('.ak-filter-bar')")
                page.wait("!!document.querySelector('.react-flow__node')")
                assert (
                    page.evaluate(
                        "document.querySelector('.ak-inventory header strong')"
                        "?.textContent.includes('All descendants') || false"
                    )
                    is False
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def _tests_only_discovery_snapshot(
    tmp_path: Path, native_schema: str, *, complete: int = 1
) -> Path:
    """Seed a Discovery snapshot containing only test files and zero relationships."""
    path = tmp_path / f"tests_only_complete_{complete}.sqlite"
    part = "app"
    mod_id = record_key("module", "tests.test_only", part)
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=?,truncated=0", (complete,))
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python','complete',1,0,0,0,0,0)"
        )
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'tests/test_only.py')")
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference("tests/test_only.py", 1),),
        )
        db.execute(
            "INSERT INTO element"
            "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
            "VALUES (?,'tests.test_only','module','system','app','python',"
            "'tests/test_only.py',1,'unknown',1,'{}')",
            (mod_id,),
        )
    return path


def _unresolved_call_with_imports_snapshot(tmp_path: Path, native_schema: str) -> Path:
    """Seed a Discovery snapshot with drawn imports and an unresolved (undrawn) call."""
    path = tmp_path / "unresolved_call_imports.sqlite"
    part = "app"
    a_id = record_key("module", "app.a", part)
    b_id = record_key("module", "app.b", part)
    fn_a = record_key("definition", "fn-a", part)
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python','complete',2,1,1,1,1,1)"
        )
        for loc_id, file_path in ((1, "app/a.py"), (2, "app/b.py")):
            db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc_id, file_path))
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
                (loc_id, location_reference(file_path, 1), loc_id),
            )
        db.executemany(
            "INSERT INTO element"
            "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
            "VALUES (?,?,'module','system','app','python',?,?,'unknown',0,'{}')",
            [(a_id, "app.a", "app/a.py", 1), (b_id, "app.b", "app/b.py", 2)],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
            "VALUES (?,'app.a.run','function',?,'app','python','fn-a',?)",
            (fn_a, a_id, json.dumps({"module": "app.a"})),
        )
        imp_id = 'relation:import_site:["app","imp-1"]'
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,?,'import_site','app','local','imp-1','app.a','app.b',?)",
            (
                imp_id,
                a_id,
                b_id,
                json.dumps(
                    {"source_module": "app.a", "target_module": "app.b", "evidence_class": "FACT"}
                ),
            ),
        )
        call_id = 'relation:call:["app","call-unres"]'
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,NULL,'call','app','unresolved','call-unres','app.a.run','dynamic_fn',?)",
            (
                call_id,
                fn_a,
                json.dumps(
                    {
                        "source_module": "app.a",
                        "expression": "dynamic_fn()",
                        "targets": [],
                        "status": "unresolved",
                        "candidates_truncated": False,
                        "candidates": [],
                    }
                ),
            ),
        )
        db.execute(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,"
            "relation_id,aggregate_id,origin,target_name) "
            "VALUES (0,?,?,'import_site','local',1,1,?,?,'observed_static','app.b')",
            (
                a_id,
                b_id,
                imp_id,
                json.dumps(
                    ["system", "components", "", a_id, b_id, "import_site", "local", False],
                    separators=(",", ":"),
                ),
            ),
        )
        db.execute(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,"
            "relation_id,aggregate_id,origin,target_name) "
            "VALUES (1,?,NULL,'call','unresolved',1,1,?,?,'observed_static','dynamic_fn')",
            (
                a_id,
                call_id,
                json.dumps(
                    ["system", "components", "", a_id, None, "call", "unresolved", False],
                    separators=(",", ":"),
                ),
            ),
        )
    return path


def test_excluded_tests_incomplete_coverage_and_inspect_evidence_continuations(
    tmp_path: Path, native_schema: str
) -> None:
    # Blocker 3B: test-only Discovery scope with hideTests=true & relationships.length===0
    # must report excluded_tests (never zero_observed) with working Include tests buttons.
    tests_only = _tests_only_discovery_snapshot(tmp_path, native_schema, complete=1)
    with studio(tmp_path, tests_only, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'excluded_tests'"
        )
        assert page.evaluate("!!document.querySelector('button.studio-include-tests')") is True
        _pointer_click(page, '.ak-empty-notice [data-empty-action="include_tests"]')
        page.wait("document.body.innerText.includes('test_only.py')")
        assert page.evaluate("document.querySelector('.ak-empty-notice')") is None

    # Blocker 4: incomplete coverage (complete=0, truncated=0) must NEVER claim zero_observed.
    incomplete_snap = _tests_only_discovery_snapshot(tmp_path, native_schema, complete=0)
    with studio(tmp_path, incomplete_snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'unloaded_results'"
        )
        notice_text = page.evaluate("document.querySelector('.ak-empty-notice').innerText")
        assert "complete snapshot" not in notice_text.lower()

    # Blocker 2 + 3A: calls facet with 0 drawn calls and 1 drawn import must NOT be hijacked
    # into filtered_out, and clicking "Inspect unresolved evidence" must open the Inspector.
    unresolved_snap = _unresolved_call_with_imports_snapshot(tmp_path, native_schema)
    with studio(tmp_path, unresolved_snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("!!document.querySelector('#map-facets select')")
        page.evaluate("""(() => {
            const select = document.querySelector('#map-facets select');
            select.value = 'calls';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason"
            " === 'unresolved_evidence'"
        )
        _pointer_click(page, '.ak-empty-notice [data-empty-action="inspect_evidence"]')
        page.wait("document.querySelector('#selection-details')?.innerText.includes('unresolved')")


def _import_targets_snapshot(
    tmp_path: Path,
    native_schema: str,
    *,
    name: str,
    complete: int,
    include_local_control: bool,
    call_state: str = "complete",
) -> Path:
    """Seed a Discovery snapshot for external-only vs local-import and partial-call coverage."""
    path = tmp_path / f"{name}.sqlite"
    part = "app"
    lower = complete == 0
    level = "unknown" if lower else "normal"
    modules = [
        (
            "app.ext_only",
            "app/ext_only.py",
            {"import_targets": {"count": 1, "level": level, "lower_bound": lower}},
        ),
    ]
    if include_local_control:
        modules.extend(
            [
                (
                    "app.local_mod",
                    "app/local_mod.py",
                    {"import_targets": {"count": 1, "level": level, "lower_bound": lower}},
                ),
                (
                    "app.helper",
                    "app/helper.py",
                    {"import_targets": {"count": 0, "level": level, "lower_bound": lower}},
                ),
            ]
        )
    ids = {mod_name: record_key("module", mod_name, part) for mod_name, _, _ in modules}
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=?,truncated=0", (complete,))
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python',?,?,0,0,0,0,?)",
            (call_state, len(modules), 2 if include_local_control else 1),
        )
        for loc_id, (_, file_path, _) in enumerate(modules, 1):
            db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc_id, file_path))
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
                (loc_id, location_reference(file_path, 1), loc_id),
            )
        for loc_id, (mod_name, file_path, body) in enumerate(modules, 1):
            db.execute(
                "INSERT INTO element"
                "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
                "VALUES (?,?,'module','system','app','python',?,?,'unknown',0,?)",
                (ids[mod_name], mod_name, file_path, loc_id, json.dumps(body)),
            )
        if include_local_control:
            imp_id = 'relation:import_site:["app","imp-local"]'
            db.execute(
                "INSERT INTO relation"
                "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
                "VALUES (?,?,?,'import_site','app','local','imp-local',"
                "'app.local_mod','app.helper',?)",
                (
                    imp_id,
                    ids["app.local_mod"],
                    ids["app.helper"],
                    json.dumps(
                        {
                            "source_module": "app.local_mod",
                            "target_module": "app.helper",
                            "evidence_class": "FACT",
                        }
                    ),
                ),
            )
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (0,?,?,'import_site','local',1,1,?,?,'observed_static','app.helper')",
                (
                    ids["app.local_mod"],
                    ids["app.helper"],
                    imp_id,
                    json.dumps(
                        [
                            "system",
                            "components",
                            "",
                            ids["app.local_mod"],
                            ids["app.helper"],
                            "import_site",
                            "local",
                            False,
                        ],
                        separators=(",", ":"),
                    ),
                ),
            )
    return path


def _owner_requires_child_snapshot(tmp_path: Path, native_schema: str) -> Path:
    """Seed a component scope whose owner in scope_chain declares a requires edge to a child."""
    path = tmp_path / "owner_requires_child.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,'system',?)",
            [("component:parent", "Parent", "component", "{}")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES (?,?,'component','component:parent',?)",
            [
                ("component:child_a", "ChildA", "{}"),
                ("component:child_b", "ChildB", "{}"),
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES ('rel:owner-child','component:parent','component:child_a','requires',"
            "'declared','Parent','ChildA','{}')"
        )
    return path


def test_external_import_targets_and_partial_call_coverage_in_list_sorting(
    tmp_path: Path, native_schema: str
) -> None:
    def open_cards_and_sort(page, sort_field: str) -> dict[str, dict[str, str]]:
        page.evaluate("""(() => {
            const btn = [...document.querySelectorAll('.ak-scope-views button')]
              .find(b => b.innerText === 'Cards' || b.innerText.startsWith('List'));
            if (btn && btn.getAttribute('aria-pressed') !== 'true') btn.click();
        })()""")
        page.wait("!!document.querySelector('select[aria-label=\"Sort list by\"]')")
        page.evaluate(
            f"""(() => {{
                const select = document.querySelector('select[aria-label="Sort list by"]');
                select.value = {json.dumps(sort_field)};
                select.dispatchEvent(new Event('change', {{ bubbles: true }}));
            }})()"""
        )
        page.wait("document.querySelectorAll('.ak-metric-badge').length > 0")
        rows = page.evaluate("""
            [...document.querySelectorAll('.ak-inventory-section li[data-id]')].map(li => {
                const badge = li.querySelector('.ak-metric-badge');
                return {
                    id: li.dataset.id,
                    text: badge?.innerText ?? '',
                    avail: badge?.dataset.availability ?? '',
                };
            })
        """)
        return {row["id"]: row for row in rows}

    # 1. External-only module with completely empty map edges under complete coverage (all kinds):
    #    must show Unknown (unavailable, external/builtin imports omitted), NEVER `0 out`,
    #    while the card itself still renders the published `1 import target` measure.
    ext_only_complete = _import_targets_snapshot(
        tmp_path, native_schema, name="ext_only_complete", complete=1, include_local_control=False
    )
    with studio(tmp_path, ext_only_complete, width=1280, height=760) as (page, url):
        open_studio(page, url)
        badges = open_cards_and_sort(page, "outgoing")
        ext_badge = next(v for k, v in badges.items() if "app.ext_only" in k)
        assert ext_badge["text"] == "Unknown"
        assert ext_badge["avail"] == "unavailable"
        assert "1 import target" in page.evaluate("document.body.innerText")

    # 2. External-only module vs local-import control under BOTH complete and incomplete coverage:
    #    both use the exact same counting unit and value.
    for complete, expected_avail, expected_sub in (
        (1, "measured", "1 import target"),
        (0, "lower_bound", "≥1 import targets"),
    ):
        paired = _import_targets_snapshot(
            tmp_path,
            native_schema,
            name=f"paired_complete_{complete}",
            complete=complete,
            include_local_control=True,
        )
        with studio(tmp_path, paired, width=1280, height=760) as (page, url):
            open_studio(page, url)
            badges = open_cards_and_sort(page, "outgoing")
            ext_badge = next(v for k, v in badges.items() if "app.ext_only" in k)
            local_badge = next(v for k, v in badges.items() if "app.local_mod" in k)
            assert ext_badge["avail"] == expected_avail
            assert local_badge["avail"] == expected_avail
            assert expected_sub in ext_badge["text"]
            assert expected_sub in local_badge["text"]

    # 3. Complete snapshot with call_coverage_partial=true and empty edges (all kinds active):
    #    both incoming and outgoing stay Unknown (unavailable), NEVER claiming measured counts
    #    while call coverage is partial.
    partial_calls = _import_targets_snapshot(
        tmp_path,
        native_schema,
        name="partial_calls_complete",
        complete=1,
        include_local_control=False,
        call_state="partial",
    )
    unmeasured_id = record_key("module", "app.unmeasured", "app")
    with sqlite3.connect(partial_calls) as db:
        db.execute("INSERT INTO source_file(file_id,path) VALUES (9,'app/unmeasured.py')")
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (9,?,9,1)",
            (location_reference("app/unmeasured.py", 1),),
        )
        db.execute(
            "INSERT INTO element"
            "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
            "VALUES (?,'app.unmeasured','module','system','app','python',"
            "'app/unmeasured.py',9,'unknown',0,'{}')",
            (unmeasured_id,),
        )
    with studio(tmp_path, partial_calls, width=1280, height=760) as (page, url):
        open_studio(page, url)
        incoming_badges = open_cards_and_sort(page, "incoming")
        for badge in incoming_badges.values():
            assert badge["avail"] == "unavailable"
            assert badge["text"] == "Unknown"
        outgoing_badges = open_cards_and_sort(page, "outgoing")
        unmeasured_out = next(v for k, v in outgoing_badges.items() if "app.unmeasured" in k)
        assert unmeasured_out["avail"] == "unavailable"
        assert unmeasured_out["text"] == "Unknown"
        ext_out = next(v for k, v in outgoing_badges.items() if "app.ext_only" in k)
        assert ext_out["avail"] == "unavailable"
        assert ext_out["text"] == "Unknown"


def test_declared_owner_to_child_requires_has_no_false_missing_endpoint_notice(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _owner_requires_child_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        page.wait("!!document.querySelector('[data-id=\"component:parent\"]')")
        page.evaluate(
            "document.querySelector('[data-id=\"component:parent\"]')"
            ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
        )
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'Parent'"
        )
        page.evaluate("""(() => {
            const select = document.querySelector('#map-facets select');
            select.value = 'declared';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")
        assert page.evaluate("document.querySelector('.ak-empty-notice')") is None


def _open_list_and_sort(page, sort_field: str) -> dict[str, dict[str, str]]:
    page.evaluate("""(() => {
        const btn = [...document.querySelectorAll('.ak-scope-views button')]
          .find(b => b.innerText === 'Cards' || b.innerText.startsWith('List'));
        if (btn && btn.getAttribute('aria-pressed') !== 'true') btn.click();
    })()""")
    page.wait("!!document.querySelector('select[aria-label=\"Sort list by\"]')")
    page.evaluate(
        f"""(() => {{
            const select = document.querySelector('select[aria-label="Sort list by"]');
            select.value = {json.dumps(sort_field)};
            select.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()"""
    )
    page.wait("document.querySelectorAll('.ak-metric-badge').length > 0")
    rows = page.evaluate("""
        [...document.querySelectorAll('.ak-inventory-section li[data-id]')].map(li => {
            const badge = li.querySelector('.ak-metric-badge');
            return {
                id: li.dataset.id,
                text: badge?.innerText ?? '',
                avail: badge?.dataset.availability ?? '',
                title: badge?.getAttribute('title') ?? '',
            };
        })
    """)
    return {row["id"]: row for row in rows}


def _verification_call_coverage_snapshot(
    tmp_path: Path,
    native_schema: str,
    *,
    name: str,
    call_state: str | None,
    with_call_edge: bool = False,
) -> Path:
    """Seed a PASS verification snapshot with complete, partial, or omitted call coverage."""
    path = tmp_path / f"{name}.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET status='PASS',complete=1,truncated=0")
        if call_state is not None:
            db.execute(
                "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed) "
                "VALUES ('app','python',?,2)",
                (call_state,),
            )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:alpha", "Alpha"), ("component:beta", "Beta")],
        )
        if with_call_edge:
            db.execute(
                "INSERT INTO relation"
                "(id,source,target,kind,resolution,source_name,target_name,body) "
                "VALUES ('rel:call-1','component:alpha','component:beta','call','resolved',"
                "'Alpha','Beta','{}')"
            )
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (0,'component:alpha','component:beta','call','resolved',1,1,"
                "'rel:call-1','agg:call-1','observed_static','Beta')"
            )
    return path


def test_pass_verdict_violations_and_verification_call_coverage_states(
    tmp_path: Path, native_schema: str
) -> None:
    # 1. PASS verification snapshot with complete call coverage and empty edges:
    #    - Violations stay Binding: Unavailable for BOTH selected and unselected items (never 0).
    #    - Scan-backed structure view (activeKinds omitted -> calls participate) keeps incoming/
    #      outgoing Unknown ("Call counts not published") per AD-4027, never proving 0 calls.
    complete_snap = _verification_call_coverage_snapshot(
        tmp_path, native_schema, name="verif_pass_complete", call_state="complete"
    )
    with studio(tmp_path, complete_snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        viol_badges = _open_list_and_sort(page, "violations")
        # Select alpha, leave beta unselected; both must report Binding: Unavailable.
        _pointer_click(
            page,
            '.ak-inventory-section li[data-id="component:alpha"] .ak-inventory-item',
        )
        page.wait("document.querySelector('#selection-details')?.innerText.includes('Alpha')")
        viol_badges = _open_list_and_sort(page, "violations")
        for comp_id in ("component:alpha", "component:beta"):
            assert viol_badges[comp_id]["avail"] == "unavailable"
            assert "Binding: Unavailable" in viol_badges[comp_id]["text"]
            assert "0 violations" not in viol_badges[comp_id]["text"]

        # Scan-backed all-kinds view keeps call-participating counts unavailable (AD-4027).
        in_badges = _open_list_and_sort(page, "incoming")
        assert in_badges["component:alpha"]["avail"] == "unavailable"
        assert in_badges["component:alpha"]["text"] == "Unknown"
        assert "Call counts not published" in in_badges["component:alpha"]["title"]
        out_badges = _open_list_and_sort(page, "outgoing")
        assert out_badges["component:alpha"]["avail"] == "unavailable"
        assert out_badges["component:alpha"]["text"] == "Unknown"
        assert "Call counts not published" in out_badges["component:alpha"]["title"]

    # 2. Verification snapshots with partial (true) vs omitted (undefined) call coverage:
    #    - Per AD-4027, Studio never sums call edges into incoming/outgoing counts regardless
    #      of whether call edges are empty or present (stays Unknown: "Call counts not published").
    for state_name, call_state in (("partial", "partial"), ("omitted", None)):
        empty_snap = _verification_call_coverage_snapshot(
            tmp_path,
            native_schema,
            name=f"verif_empty_{state_name}",
            call_state=call_state,
            with_call_edge=False,
        )
        with studio(tmp_path, empty_snap, width=1280, height=760) as (page, url):
            open_studio(page, url)
            in_badges = _open_list_and_sort(page, "incoming")
            assert in_badges["component:alpha"]["avail"] == "unavailable"
            assert in_badges["component:alpha"]["text"] == "Unknown"
            assert "Call counts not published" in in_badges["component:alpha"]["title"]
            out_badges = _open_list_and_sort(page, "outgoing")
            assert out_badges["component:alpha"]["avail"] == "unavailable"
            assert out_badges["component:alpha"]["text"] == "Unknown"
            assert "Call counts not published" in out_badges["component:alpha"]["title"]

        observed_snap = _verification_call_coverage_snapshot(
            tmp_path,
            native_schema,
            name=f"verif_obs_{state_name}",
            call_state=call_state,
            with_call_edge=True,
        )
        with studio(tmp_path, observed_snap, width=1280, height=760) as (page, url):
            open_studio(page, url)
            page.wait("!!document.querySelector('#map-facets select')")
            page.evaluate("""(() => {
                const select = document.querySelector('#map-facets select');
                select.value = 'calls';
                select.dispatchEvent(new Event('change', { bubbles: true }));
            })()""")
            out_badges = _open_list_and_sort(page, "outgoing")
            assert out_badges["component:alpha"]["avail"] == "unavailable"
            assert out_badges["component:alpha"]["text"] == "Unknown"
            assert "Call counts not published" in out_badges["component:alpha"]["title"]
            in_badges = _open_list_and_sort(page, "incoming")
            assert in_badges["component:beta"]["avail"] == "unavailable"
            assert in_badges["component:beta"]["text"] == "Unknown"
            assert "Call counts not published" in in_badges["component:beta"]["title"]


def _ad4027_multi_edge_call_snapshot(tmp_path: Path, native_schema: str) -> Path:
    """Seed a Discovery snapshot where one call emits multiple map edges alongside imports."""
    path = tmp_path / "ad4027_multi_edge_call.sqlite"
    part = "app"
    modules = [
        (
            "app.caller",
            "app/caller.py",
            {
                "physical_lines": {"count": 150, "level": "normal", "lower_bound": False},
                "import_targets": {"count": 1, "level": "normal", "lower_bound": False},
                "recorded_calls": 1,
            },
        ),
        (
            "app.target_a",
            "app/target_a.py",
            {
                "physical_lines": {"count": 40, "level": "normal", "lower_bound": False},
                "import_targets": {"count": 2, "level": "normal", "lower_bound": False},
                "recorded_calls": 0,
            },
        ),
        (
            "app.target_b",
            "app/target_b.py",
            {
                "physical_lines": {"count": 20, "level": "normal", "lower_bound": False},
                "import_targets": {"count": 0, "level": "normal", "lower_bound": False},
                "recorded_calls": 0,
            },
        ),
    ]
    ids = {name: record_key("module", name, part) for name, _, _ in modules}
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python','partial',3,3,1,3,1,3)"
        )
        for loc_id, (_, file_path, _) in enumerate(modules, 1):
            db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc_id, file_path))
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
                (loc_id, location_reference(file_path, 1), loc_id),
            )
        for loc_id, (name, file_path, body) in enumerate(modules, 1):
            db.execute(
                "INSERT INTO element"
                "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
                "VALUES (?,?,'module','system','app','python',?,?,'unknown',0,?)",
                (ids[name], name, file_path, loc_id, json.dumps(body)),
            )
        # Local imports: caller -> target_a (3 sites, 1 distinct target);
        # target_a -> target_b (1 site, 2 distinct targets incl. external).
        imp_rows = [
            (0, "imp-caller-a", "app.caller", "app.target_a", 3),
            (1, "imp-a-b", "app.target_a", "app.target_b", 1),
        ]
        for seq, fact_id, src, dst, count in imp_rows:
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
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (?,?,?,'import_site','local',?,1,?,?,'observed_static',?)",
                (
                    seq,
                    ids[src],
                    ids[dst],
                    count,
                    rel_id,
                    json.dumps(
                        [
                            "system",
                            "components",
                            "",
                            ids[src],
                            ids[dst],
                            "import_site",
                            "local",
                            False,
                        ],
                        separators=(",", ":"),
                    ),
                    dst,
                ),
            )
        # One call represented by two candidate call map edges (caller -> target_a and target_b).
        call_rows = [
            (2, "call-cand-a", "app.caller", "app.target_a"),
            (3, "call-cand-b", "app.caller", "app.target_b"),
        ]
        for seq, fact_id, src, dst in call_rows:
            rel_id = f'relation:call:["app","{fact_id}"]'
            db.execute(
                "INSERT INTO relation"
                "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
                "VALUES (?,?,?,'call','app','candidate',?,?,?,?)",
                (
                    rel_id,
                    ids[src],
                    ids[dst],
                    fact_id,
                    src,
                    dst,
                    json.dumps(
                        {
                            "source_module": src,
                            "expression": "dispatch()",
                            "targets": [dst],
                            "status": "candidate",
                            "candidates_truncated": False,
                            "candidates": [dst],
                        }
                    ),
                ),
            )
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (?,?,?,'call','candidate',2,1,?,?,'observed_static',?)",
                (
                    seq,
                    ids[src],
                    ids[dst],
                    rel_id,
                    json.dumps(
                        [
                            "system",
                            "components",
                            "",
                            ids[src],
                            ids[dst],
                            "call",
                            "candidate",
                            False,
                        ],
                        separators=(",", ":"),
                    ),
                    dst,
                ),
            )
    return path


def test_ad4027_multi_edge_call_never_summed_while_imports_and_size_keep_working(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _ad4027_multi_edge_call_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snap, width=1280, height=760) as (page, url):
        open_studio(page, url)

        # 1. Auto-selected Imports facet: uses published import_targets consistently
        #    (target_a: 2 import targets > caller: 1 import target), unaffected by call edges.
        imp_out = _open_list_and_sort(page, "outgoing")
        caller_id = next(k for k in imp_out if "app.caller" in k)
        target_a_id = next(k for k in imp_out if "app.target_a" in k)
        target_b_id = next(k for k in imp_out if "app.target_b" in k)
        assert imp_out[target_a_id]["text"] == "2 import targets"
        assert imp_out[target_a_id]["avail"] == "measured"
        assert imp_out[caller_id]["text"] == "1 import target"
        assert imp_out[caller_id]["avail"] == "measured"
        assert imp_out[target_b_id]["text"] == "0 import targets"
        rows_order = page.evaluate(
            "[...document.querySelectorAll('.ak-inventory-section li[data-id]')]"
            ".map(li => li.dataset.id)"
        )
        assert rows_order == [target_a_id, caller_id, target_b_id]

        # 2. Switch to Calls facet: multiple map edges for one call MUST NOT be summed into
        #    incoming/outgoing counts (stays Unknown / unavailable with AD-4027 note).
        page.evaluate("""(() => {
            const select = document.querySelector('#map-facets select');
            select.value = 'calls';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        calls_out = _open_list_and_sort(page, "outgoing")
        for mod_id in (caller_id, target_a_id, target_b_id):
            assert calls_out[mod_id]["avail"] == "unavailable"
            assert calls_out[mod_id]["text"] == "Unknown"
            assert "Call counts not published" in calls_out[mod_id]["title"]
        calls_in = _open_list_and_sort(page, "incoming")
        for mod_id in (caller_id, target_a_id, target_b_id):
            assert calls_in[mod_id]["avail"] == "unavailable"
            assert calls_in[mod_id]["text"] == "Unknown"
            assert "Call counts not published" in calls_in[mod_id]["title"]

        # 3. Size (lines) sorting still works cleanly on the Calls facet.
        lines_badges = _open_list_and_sort(page, "lines")
        assert lines_badges[caller_id]["text"] == "150 lines"
        assert lines_badges[target_a_id]["text"] == "40 lines"
        assert lines_badges[target_b_id]["text"] == "20 lines"


def test_disabled_kinds_and_scope_filters_do_not_leak_unfiltered_import_targets(
    tmp_path: Path, native_schema: str
) -> None:
    snap = _import_targets_snapshot(
        tmp_path,
        native_schema,
        name="filters_vs_import_targets",
        complete=1,
        include_local_control=True,
        call_state="complete",
    )
    with studio(tmp_path, snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        # 1. Default (Imports enabled): local_mod shows 1 import target (measured).
        badges = _open_list_and_sort(page, "outgoing")
        local_id = next(k for k in badges if "app.local_mod" in k)
        assert badges[local_id]["text"] == "1 import target"
        assert badges[local_id]["avail"] == "measured"

        # 2. Disable all kinds (uncheck Imports): must show 0 out, never import_targets.
        _pointer_click(page, '[data-filter-kind="imports"]')
        page.wait(
            "document.querySelector('[data-filter-kind=\"imports\"]')"
            ".getAttribute('aria-pressed') === 'false'"
        )
        badges_disabled = _open_list_and_sort(page, "outgoing")
        assert badges_disabled[local_id]["text"] == "0 out"
        assert badges_disabled[local_id]["avail"] == "measured"

        # Re-enable Imports via Reset filters.
        _pointer_click(page, ".ak-filter-reset")
        page.wait(
            "document.querySelector('[data-filter-kind=\"imports\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )

        # 3. Select local_mod and apply Incoming direction filter:
        #    outgoing must drop to 0 out (never keep unfiltered 1 import target).
        _pointer_click(
            page,
            f".ak-inventory-section li[data-id={json.dumps(local_id)}] .ak-inventory-item",
        )
        page.wait("document.querySelector('[data-filter-direction=\"in\"]').disabled === false")
        _pointer_click(page, '[data-filter-direction="in"]')
        page.wait(
            "document.querySelector('[data-filter-direction=\"in\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )
        badges_in = _open_list_and_sort(page, "outgoing")
        assert badges_in[local_id]["text"] == "0 out"
        assert "import target" not in badges_in[local_id]["text"]

        # 4. Reset direction to All and apply Crossing / External boundary filter:
        #    must NOT leak unfiltered 1 import target and must stay Unknown (unavailable).
        _pointer_click(page, '[data-filter-direction="all"]')
        _pointer_click(page, '[data-filter-boundary="crossing"]')
        page.wait(
            "document.querySelector('[data-filter-boundary=\"crossing\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )
        badges_crossing = _open_list_and_sort(page, "outgoing")
        assert badges_crossing[local_id]["avail"] == "unavailable"
        assert badges_crossing[local_id]["text"] == "Unknown"


def test_parent_group_direction_filter_retains_descendant_edges(
    tmp_path: Path, native_schema: str
) -> None:
    snap = layered_snapshot(
        tmp_path, native_schema, ["Core", "App"], per_layer=1, part=True, requires=True
    )
    with studio(tmp_path, snap, width=1280, height=760) as (page, url):
        open_studio(page, url)
        # Open part:main so layer groups App (containing app-1) and Core (containing core-0) show.
        page.wait("!!document.querySelector('.react-flow__node[data-id=\"part:main\"]')")
        page.evaluate(
            "document.querySelector('.react-flow__node[data-id=\"part:main\"]')"
            ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
        )
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'main'"
        )
        page.wait("!!document.querySelector('#map-facets select')")
        page.evaluate("""(() => {
            const select = document.querySelector('#map-facets select');
            select.value = 'declared';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")

        # Select the parent layer group `App` via Space on its group-name button (onSelect).
        page.wait("!!document.querySelector('.ak-wb-group-name[aria-label=\"App, layer\"]')")
        page.evaluate(
            "document.querySelector('.ak-wb-group-name[aria-label=\"App, layer\"]').focus()"
        )
        _press_key(page, " ", "Space", 32)
        page.wait("document.querySelector('[data-filter-direction=\"out\"]').disabled === false")

        # Outgoing on parent layer `App` retains descendant edge app-1 -> core-0 with 0 hidden.
        _pointer_click(page, '[data-filter-direction="out"]')
        page.wait(
            "document.querySelector('[data-filter-direction=\"out\"]')"
            ".getAttribute('aria-pressed') === 'true'"
        )
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")
        assert page.evaluate("document.querySelector('.ak-empty-notice')") is None
        assert (
            page.evaluate("document.querySelector('.ak-filter-badge[data-state=\"filtered\"]')")
            is None
        )

        # Incoming on parent layer `App` hides app-1 -> core-0 and shows filtered_out notice.
        _pointer_click(page, '[data-filter-direction="in"]')
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'filtered_out'"
        )
        assert "1 relationship hidden" in page.evaluate(
            "document.querySelector('.ak-empty-notice').innerText"
        )

        # Switch back to Outgoing and check List view metrics reflect the retained descendant edge.
        _pointer_click(page, '[data-filter-direction="out"]')
        page.wait("!document.querySelector('.ak-empty-notice')")
        out_badges = _open_list_and_sort(page, "outgoing")
        assert "1 out" in out_badges["component:app-1"]["text"]


def _within_card_calls_snapshot(
    tmp_path: Path, native_schema: str, *, name: str, within_calls: int
) -> Path:
    """Seed a complete Discovery snapshot with 0 or N resolved calls aggregated within one card."""
    path = tmp_path / f"{name}.sqlite"
    part = "app"
    a_id = record_key("module", "app.a", part)
    b_id = record_key("module", "app.b", part)
    fn_a1 = record_key("definition", "fn-a1", part)
    fn_a2 = record_key("definition", "fn-a2", part)
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed,"
            "files_with_symbols,files_with_calls,symbols_count,calls_count,imports_count) "
            "VALUES ('app','python','complete',2,?,?,?,?,1)",
            (
                1 if within_calls else 0,
                1 if within_calls else 0,
                2 if within_calls else 0,
                within_calls,
            ),
        )
        for loc_id, file_path in ((1, "app/a.py"), (2, "app/b.py")):
            db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc_id, file_path))
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
                (loc_id, location_reference(file_path, 1), loc_id),
            )
        db.executemany(
            "INSERT INTO element"
            "(id,name,kind,parent,part,language,path,source_loc_id,ownership,is_test,body) "
            "VALUES (?,?,'module','system','app','python',?,?,'unknown',0,'{}')",
            [(a_id, "app.a", "app/a.py", 1), (b_id, "app.b", "app/b.py", 2)],
        )
        imp_id = 'relation:import_site:["app","imp-ab"]'
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
            "VALUES (?,?,?,'import_site','app','local','imp-ab','app.a','app.b',?)",
            (
                imp_id,
                a_id,
                b_id,
                json.dumps(
                    {"source_module": "app.a", "target_module": "app.b", "evidence_class": "FACT"}
                ),
            ),
        )
        db.execute(
            "INSERT INTO system_map_edge"
            "(seq,source,target,kind,resolution,count,aggregate,"
            "relation_id,aggregate_id,origin,target_name) "
            "VALUES (0,?,?,'import_site','local',1,1,?,?,'observed_static','app.b')",
            (
                a_id,
                b_id,
                imp_id,
                json.dumps(
                    ["system", "components", "", a_id, b_id, "import_site", "local", False],
                    separators=(",", ":"),
                ),
            ),
        )
        if within_calls > 0:
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
                "VALUES (?,?,'function',?,'app','python',?,?)",
                [
                    (fn_a1, "app.a.entry", a_id, "fn-a1", json.dumps({"module": "app.a"})),
                    (fn_a2, "app.a.helper", a_id, "fn-a2", json.dumps({"module": "app.a"})),
                ],
            )
            for idx in range(1, within_calls + 1):
                call_id = f'relation:call:["app","call-within-{idx}"]'
                db.execute(
                    "INSERT INTO relation"
                    "(id,source,target,kind,part,resolution,fact_id,source_name,target_name,body) "
                    "VALUES (?,?,?,'call','app','resolved',?,'app.a.entry','app.a.helper',?)",
                    (
                        call_id,
                        fn_a1,
                        fn_a2,
                        f"call-within-{idx}",
                        json.dumps(
                            {
                                "source_module": "app.a",
                                "target_definition_id": "fn-a2",
                                "expression": "helper()",
                                "targets": ["app.a.helper"],
                                "status": "resolved",
                                "candidates_truncated": False,
                                "candidates": ["app.a.helper"],
                            }
                        ),
                    ),
                )
            db.execute(
                "INSERT INTO system_map_edge"
                "(seq,source,target,kind,resolution,count,aggregate,"
                "relation_id,aggregate_id,origin,target_name) "
                "VALUES (1,?,?,'call','resolved',?,1,?,?,'observed_static','app.a.helper')",
                (
                    a_id,
                    a_id,
                    within_calls,
                    'relation:call:["app","call-within-1"]',
                    json.dumps(
                        ["system", "components", "", a_id, a_id, "call", "resolved", False],
                        separators=(",", ":"),
                    ),
                ),
            )
    return path


def test_within_card_calls_preserved_vs_zero_calls_control(
    tmp_path: Path, native_schema: str
) -> None:
    test_box = 'label.studio-control[data-code-scope] input[type="checkbox"]'

    # 1. Complete, tests-included snapshot with 6 resolved calls aggregated within app.a:
    #    must report within_card_only (never zero_observed), agree with emptyFacetInfo,
    #    and provide a working inspect_evidence action.
    with_calls = _within_card_calls_snapshot(
        tmp_path, native_schema, name="within_card_6_calls", within_calls=6
    )
    with studio(tmp_path, with_calls, width=1280, height=760) as (page, url):
        open_studio(page, url)
        _pointer_click(page, test_box)
        page.wait(f"document.querySelector({json.dumps(test_box)}).checked")
        page.wait("!!document.querySelector('#map-facets select option[value=\"calls\"]')")
        page.evaluate("""(() => {
            const select = document.querySelector('#map-facets select');
            select.value = 'calls';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait(
            "document.querySelector('.ak-empty-notice')?.dataset.emptyReason === 'within_card_only'"
        )
        notice_text = page.evaluate("document.querySelector('.ak-empty-notice').innerText")
        assert "6 sites within one card" in notice_text
        assert "zero observed relationships" not in notice_text.lower()
        # Agreement with emptyFacetInfo rendered in UndrawnEvidence.
        assert "6 sites within one card" in page.evaluate("document.body.innerText")
        _pointer_click(page, '.ak-empty-notice [data-empty-action="inspect_evidence"]')
        page.wait("document.querySelector('#selection-details')?.innerText.includes('app.a')")

    # 2. Zero-calls control (same complete, tests-included setup with 0 calls):
    #    no Calls facet or within_card_only notice; empty scope reports zero_observed.
    zero_calls = _within_card_calls_snapshot(
        tmp_path, native_schema, name="within_card_0_calls", within_calls=0
    )
    with studio(tmp_path, zero_calls, width=1280, height=760) as (page, url):
        open_studio(page, url)
        _pointer_click(page, test_box)
        page.wait(f"document.querySelector({json.dumps(test_box)}).checked")
        assert (
            page.evaluate("!!document.querySelector('#map-facets select option[value=\"calls\"]')")
            is False
        )
        assert page.evaluate("document.querySelector('.ak-empty-notice')") is None


def test_disabling_show_tests_from_test_module_recovers_to_included_ancestor(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = _discovery_filter_snapshot(tmp_path, native_schema)
    part = "app"
    test_mod_id = record_key("module", "tests.test_big", part)
    test_cls_id = record_key("definition", "cls-test-big", part)
    test_fn_id = record_key("definition", "fn-test-big", part)
    with sqlite3.connect(snapshot) as db:
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
            "VALUES (?,?,?,?,'app','python',?,?)",
            [
                (
                    test_cls_id,
                    "tests.test_big.TestBig",
                    "class",
                    test_mod_id,
                    "cls-test-big",
                    json.dumps({"module": "tests.test_big"}),
                ),
                (
                    test_fn_id,
                    "tests.test_big.TestBig.test_run",
                    "function",
                    test_cls_id,
                    "fn-test-big",
                    json.dumps({"module": "tests.test_big"}),
                ),
            ],
        )

    test_box = 'label.studio-control[data-code-scope] input[type="checkbox"]'
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        open_studio(page, url)

        # 1. Enable Show tests, open test module tests.test_big, then open TestBig inside it.
        _pointer_click(page, test_box)
        page.wait(f"document.querySelector({json.dumps(test_box)}).checked")
        page.evaluate("""(() => {
            const btn = [...document.querySelectorAll('.ak-scope-views button')]
              .find(b => b.innerText === 'Cards' || b.innerText.startsWith('List'));
            if (btn && btn.getAttribute('aria-pressed') !== 'true') btn.click();
        })()""")
        crumb_js = "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent || ''"
        test_row_sel = f".ak-inventory-section li[data-id={json.dumps(test_mod_id)}]"
        page.wait(f"!!document.querySelector({json.dumps(test_row_sel)})")
        test_card = f"{test_row_sel} .ak-wb-card-button"
        page.evaluate(f"document.querySelector({json.dumps(test_card)}).click()")
        page.wait(f"({crumb_js}) !== 'System' && ({crumb_js}).toLowerCase().includes('test')")
        mod_crumb = page.evaluate(crumb_js)
        # Open the class definition inside the test module.
        page.wait("!!document.querySelector('.ak-member-source')")
        _pointer_click(page, ".ak-member-source")
        page.wait(f"({crumb_js}) !== {json.dumps(mod_crumb)}")
        cls_crumb = page.evaluate(crumb_js)
        assert cls_crumb != "System"
        assert "test" in cls_crumb.lower()

        # 2. Disable Show tests while inside TestBig: must recover cleanly to System with NO error.
        _pointer_click(page, test_box)
        page.wait(f"!document.querySelector({json.dumps(test_box)}).checked")
        page.wait(
            "document.querySelector('#architecture-notice')?.dataset.scopeState === 'complete'"
        )
        notice_js = "document.querySelector('#architecture-notice')?.innerText || ''"
        notice_text = page.evaluate(notice_js)
        assert "unknown map parent" not in notice_text.lower()
        assert page.evaluate(crumb_js) == "System"
        reconcile_text = page.evaluate(
            "document.querySelector('#studio-reconcile-notice')?.innerText || ''"
        )
        assert "excluded when tests are hidden" in reconcile_text.lower()

        # 3. Control: enable Show tests, open production module app.big, disable Show tests ->
        #    production scope MUST remain intact without bouncing to System.
        _pointer_click(page, test_box)
        page.wait(f"document.querySelector({json.dumps(test_box)}).checked")
        big_id = record_key("module", "app.big", part)
        page.evaluate("""(() => {
            const btn = [...document.querySelectorAll('.ak-scope-views button')]
              .find(b => b.innerText === 'Cards' || b.innerText.startsWith('List'));
            if (btn && btn.getAttribute('aria-pressed') !== 'true') btn.click();
        })()""")
        big_row_sel = f".ak-inventory-section li[data-id={json.dumps(big_id)}]"
        page.wait(f"!!document.querySelector({json.dumps(big_row_sel)})")
        big_card = f"{big_row_sel} .ak-wb-card-button"
        page.evaluate(f"document.querySelector({json.dumps(big_card)}).click()")
        page.wait(f"({crumb_js}).toLowerCase().includes('big')")
        _pointer_click(page, test_box)
        page.wait(f"!document.querySelector({json.dumps(test_box)}).checked")
        page.wait(
            "document.querySelector('#architecture-notice')?.dataset.scopeState === 'complete'"
        )
        assert "big" in page.evaluate(crumb_js)
        assert "unknown map parent" not in page.evaluate(notice_js).lower()
