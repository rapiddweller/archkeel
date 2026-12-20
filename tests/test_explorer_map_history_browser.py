# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A history jump that arrives between a commit and its effects keeps the map consistent."""

import json
from pathlib import Path

import pytest
from studio_dataset import open_studio, studio, two_folder_snapshot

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
