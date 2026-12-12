# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check declared interface navigation in Explore."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from explorer_support import browser
from studio_dataset import READY
from test_studio_ux_context_browser import _start_studio, _write_project

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_explore_opens_declared_interface(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    _write_project(root)
    engine_contract = root / "src/core/engine/.archkeel.json"
    engine_doc = json.loads(engine_contract.read_text())
    engine_doc["requires"] = [{"component": "store", "rationale": "Store results.", "through": []}]
    engine_contract.write_text(json.dumps(engine_doc))
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        with browser(tmp_path / "chrome", width=1440, height=1000) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)
            core = '[data-id="component:core"]'
            page.wait(f"document.querySelector({json.dumps(core)}) !== null", timeout=30)
            page.evaluate(
                f"document.querySelector({json.dumps(core)})"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
            )
            engine = '[data-id="component:engine"]'
            page.wait(f"document.querySelector({json.dumps(engine)}) !== null", timeout=30)
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            page.wait("document.querySelector('.di-provider [type=button]') !== null", timeout=30)
            provider = json.dumps('.di-provider[aria-label="engine"]')
            page.evaluate(
                f"[...document.querySelector({provider}).querySelectorAll('button')]"
                ".find(b => b.textContent.trim() === 'jobs').click()"
            )
            page.wait("document.querySelector('#selection-details').innerText.includes('submit')")
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent.startsWith('Back to interfaces in')).click()"
            )
            page.wait(f"document.querySelector({provider}) !== null")
            page.evaluate("document.getElementById('explore-architecture').click()")
            page.select_map_card(f"document.querySelector({json.dumps(engine)})")
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('jobs')",
                timeout=30,
            )
            text = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "operations (1)" in text
            assert "signatures (1)" not in text
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent.trim() === 'jobs').click()"
            )
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('submit')",
                timeout=10,
            )
            text = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "token: JobToken" in text and "JobResult" in text
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent.trim() === 'Back to map').click()"
            )
            page.wait(
                "!document.querySelector('#selection-details').innerText"
                ".includes('Evaluated contract · declared interfaces')",
                timeout=10,
            )
            # Return to the map and inspect the same card again.
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            page.wait(
                "document.querySelector('#selection-details').innerText"
                ".includes('Evaluated contract · declared interfaces')",
                timeout=10,
            )
            page.evaluate("document.getElementById('explore-architecture').click()")
            page.select_map_card(f"document.querySelector({json.dumps(engine)})")
            page.wait(
                "document.getElementById('explore-declared-interfaces')"
                ".getAttribute('aria-pressed') === 'false'",
                timeout=10,
            )
            assert "Evaluated contract · declared interfaces" not in page.evaluate(
                "document.querySelector('#selection-details').innerText"
            )
            page.facet("declared")
            page.wait("document.querySelector('.ak-wb .react-flow__edge') !== null", timeout=10)
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            page.wait(
                "document.getElementById('explore-declared-interfaces')"
                ".getAttribute('aria-pressed') === 'true'",
                timeout=10,
            )
            page.evaluate("document.getElementById('explore-architecture').click()")
            page.facet("declared")
            page.evaluate(
                "document.querySelector('.ak-wb .react-flow__edge')"
                ".dispatchEvent(new MouseEvent('click', {bubbles:true}))"
            )
            page.inspect_line()
            page.wait(
                "document.getElementById('explore-declared-interfaces')"
                ".getAttribute('aria-pressed') === 'false'",
                timeout=10,
            )
    finally:
        proc.terminate()
        proc.wait(timeout=10)


def test_component_shows_its_declared_interface_before_drilldown(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "project"
    root.mkdir()
    _write_project(root)
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)
            core = """document.querySelector('[data-id="component:core"] button')"""
            page.wait(f"!!{core}", timeout=15)
            page.evaluate(f"{core}.click()")
            page.wait(
                """document.querySelector('[data-id="component:engine"]') !== null""", timeout=15
            )
            page.wait(
                "document.querySelector('.studio-interface-names')?.innerText.includes('jobs')",
                timeout=15,
            )
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            provider = """document.querySelector('.di-provider[aria-label="engine"] button')"""
            page.wait(f"!!{provider}", timeout=15)
            page.evaluate(f"{provider}.click()")
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('JobToken')",
                timeout=15,
            )
            detail = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "submit" in detail and "JobResult" in detail
    finally:
        proc.terminate()
        proc.wait(timeout=10)
