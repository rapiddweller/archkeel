# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A history jump that arrives between a commit and its effects keeps the map consistent."""

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import READY, _new_studio_store, open_studio, studio, two_folder_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_a_history_jump_during_a_scope_load_keeps_its_focus(
    tmp_path: Path, native_schema: str
) -> None:
    """A jump that arrives between a scope load and the effects of that load must still restore."""
    with studio(tmp_path, two_folder_snapshot(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        overview = "document.querySelector('.ak-discovery')"
        page.wait(f"{overview} !== null")
        page.evaluate(f"{overview}.querySelector('input').focus()")
        page.send("Input.insertText", text="m6.py")
        page.wait(f"{overview}.querySelectorAll('li button').length === 1")
        page.evaluate(f"{overview}.querySelector('li button').click()")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m6.py')")
        focused = page.evaluate("history.state")
        page.evaluate("document.querySelector('.ak-connection-toolbar button').click()")
        folder = f"{overview}?.querySelector('[data-kind=directory] button')"
        page.wait(f"!!{folder}")
        page.evaluate(f"{folder}.focus()")
        page.press("Enter")
        crumbs = "document.querySelector('#scope-breadcrumbs button')"
        page.wait(f"{crumbs} !== null")
        page.evaluate("history.back()")
        page.wait(f"{crumbs} === null && {overview} !== null")
        # A slow machine makes React yield between a commit and the effects of that commit. The
        # observer runs at that point, like a second click on Back that arrives in the gap.
        page.send("Emulation.setCPUThrottlingRate", rate=20)
        page.evaluate(
            f"""(() => {{
                const observer = new MutationObserver(() => {{
                    if (!{crumbs} || {overview}) return;
                    observer.disconnect();
                    window.jumped = true;
                    dispatchEvent(new PopStateEvent('popstate', {{state: {json.dumps(focused)}}}));
                }});
                observer.observe(document.body, {{childList: true, subtree: true}});
            }})()"""
        )
        page.evaluate("history.forward()")
        page.wait("window.jumped === true", timeout=120)
        page.send("Emulation.setCPUThrottlingRate", rate=1)
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m6.py')")


def test_a_history_jump_before_a_visit_is_recorded_replaces_that_record(
    tmp_path: Path, native_schema: str
) -> None:
    """A jump that arrives between the commit of a scope and its record must not add an entry."""
    with studio(tmp_path, two_folder_snapshot(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        overview = "document.querySelector('.ak-discovery')"
        page.wait(f"{overview} !== null")
        page.wait("typeof history.state === 'string'")
        start = page.evaluate("history.state")
        page.evaluate(
            "window.pushes = 0; const push = history.pushState.bind(history);"
            "history.pushState = (...args) => { window.pushes += 1; return push(...args); }"
        )
        crumbs = "document.querySelector('#scope-breadcrumbs button')"
        page.send("Emulation.setCPUThrottlingRate", rate=20)
        page.evaluate(
            f"""(() => {{
                const observer = new MutationObserver(() => {{
                    if (!{crumbs} || {overview}) return;
                    observer.disconnect();
                    window.jumped = true;
                    dispatchEvent(new PopStateEvent('popstate', {{state: {json.dumps(start)}}}));
                }});
                observer.observe(document.body, {{childList: true, subtree: true}});
            }})()"""
        )
        folder = f"{overview}?.querySelector('[data-kind=directory] button')"
        page.evaluate(f"{folder}.focus()")
        page.press("Enter")
        page.wait("window.jumped === true", timeout=120)
        page.send("Emulation.setCPUThrottlingRate", rate=1)
        page.wait(f"{overview} !== null && {crumbs} === null")
        painted = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"
        page.evaluate(painted)
        assert page.evaluate("window.pushes") == 0


def _four_component_snapshot(path: Path, schema: str) -> Path:
    snapshot = path / "four_components.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, schema, path, verified=True)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        db.execute(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES ('app','python',4)"
        )
        for name in ("alpha", "beta", "gamma", "delta"):
            comp_id = f"component:{name}"
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,body) "
                "VALUES (?,?,'component','system','app','python',?)",
                (comp_id, name, json.dumps({"has_children": True})),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,path,language,body) "
                "VALUES (?,?,'module',?,'app',?,'python','{}')",
                (f"module:{name}.mod", f"{name}.mod", comp_id, f"src/{name}/mod.py"),
            )
    return snapshot


def _open_from_tree(page, component_id: str, title: str) -> None:
    btn = f'button[role="treeitem"][data-component-id={json.dumps(component_id)}]'
    page.wait(f"document.querySelector({json.dumps(btn)}) !== null", 20)
    page.evaluate(
        f"document.querySelector({json.dumps(btn)})"
        ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
    )
    page.wait(
        f"document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === "
        f"{json.dumps(title)} && {READY}",
        20,
    )


def _step_history(page, action: str, expected_title: str) -> str:
    page.evaluate(f"history.{action}()")
    page.wait(
        f"document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === "
        f"{json.dumps(expected_title)} && {READY}",
        20,
    )
    return str(
        page.evaluate("document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent")
    )


def test_interrupted_back_open_records_new_scope_and_matches_completed_back(
    tmp_path: Path, native_schema: str
) -> None:
    """Macroscope Q14: opening C from the tree while Back->B is in flight cancels restore cleanly
    so C and later visits remain navigable via Back/Forward, matching completed Back->open C."""
    snapshot = _four_component_snapshot(tmp_path, native_schema)

    def _run_sequence(*, interrupt: bool) -> list[str]:
        with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
            page.send(
                "Page.addScriptToEvaluateOnNewDocument",
                source="""(() => {
                  const orig = window.fetch;
                  window.__holdBeta = false;
                  window.__betaPending = false;
                  window.__releaseBeta = null;
                  window.fetch = async (input, init) => {
                    const u = new URL(input, location.href);
                    if (
                      window.__holdBeta
                      && u.pathname === '/api/v1/map'
                      && u.searchParams.get('parent') === 'component:beta'
                    ) {
                      window.__holdBeta = false;
                      window.__betaPending = true;
                      await new Promise(resolve => { window.__releaseBeta = resolve; });
                    }
                    return orig(input, init);
                  };
                })()""",
            )
            open_studio(page, url)
            _open_from_tree(page, "component:beta", "beta")
            _open_from_tree(page, "component:alpha", "alpha")

            if interrupt:
                page.evaluate("window.__holdBeta = true")
                page.evaluate("history.back()")
                page.wait("window.__betaPending === true", 15)
                # Open gamma from the architecture tree before beta finishes loading.
                _open_from_tree(page, "component:gamma", "gamma")
                # Release the stale beta response and verify it cannot clobber gamma.
                page.evaluate("window.__releaseBeta?.()")
                page.evaluate("new Promise(r => setTimeout(r, 150))")
                assert (
                    page.evaluate(
                        "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
                    )
                    == "gamma"
                )
            else:
                _step_history(page, "back", "beta")
                _open_from_tree(page, "component:gamma", "gamma")

            _open_from_tree(page, "component:delta", "delta")
            return [
                _step_history(page, "back", "gamma"),
                _step_history(page, "back", "beta"),
                _step_history(page, "forward", "gamma"),
                _step_history(page, "forward", "delta"),
            ]

    completed_trail = _run_sequence(interrupt=False)
    interrupted_trail = _run_sequence(interrupt=True)
    assert completed_trail == ["gamma", "beta", "gamma", "delta"]
    assert interrupted_trail == completed_trail

    # Uninterrupted delayed Back must still keep the guard intact (zero spurious pushState).
    with studio(tmp_path, snapshot, width=1280, height=760) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""(() => {
              const orig = window.fetch;
              window.__holdBeta = false;
              window.__betaPending = false;
              window.__releaseBeta = null;
              window.fetch = async (input, init) => {
                const u = new URL(input, location.href);
                if (
                  window.__holdBeta
                  && u.pathname === '/api/v1/map'
                  && u.searchParams.get('parent') === 'component:beta'
                ) {
                  window.__holdBeta = false;
                  window.__betaPending = true;
                  await new Promise(resolve => { window.__releaseBeta = resolve; });
                }
                return orig(input, init);
              };
            })()""",
        )
        open_studio(page, url)
        _open_from_tree(page, "component:beta", "beta")
        _open_from_tree(page, "component:alpha", "alpha")
        page.evaluate(
            "window.__pushes = 0; const push = history.pushState.bind(history);"
            "history.pushState = (...args) => { window.__pushes += 1; return push(...args); };"
            "window.__holdBeta = true;"
        )
        page.evaluate("history.back()")
        page.wait("window.__betaPending === true", 15)
        page.evaluate("window.__releaseBeta?.()")
        page.wait(
            f"document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'beta'"
            f" && {READY}",
            20,
        )
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate("window.__pushes") == 0
        assert _step_history(page, "forward", "alpha") == "alpha"
