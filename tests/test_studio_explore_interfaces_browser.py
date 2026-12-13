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
from test_studio_token_contrast import TEXT_COLORS, _ratio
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
            board = "document.querySelector('.studio-whiteboard .ak-uml-board')"
            page.wait(f"!!{board}?.querySelector('.ak-uml-classifier')", timeout=30)
            for _ in range(2):
                colors = page.evaluate(f"({TEXT_COLORS})(document.querySelector('.ak-uml-origin'))")
                assert _ratio(*colors) >= 4.5
                page.evaluate("document.getElementById('theme').click()")
            diagram = page.evaluate(f"{board}.innerText")
            assert "web" in diagram and "engine" in diagram
            assert "submit" in diagram and "JobResult" in diagram
            assert page.evaluate(
                "document.querySelector('#selection-details .ak-uml-board') === null"
            )
            assert page.evaluate("document.querySelector('#design-tool-connect') === null")
            page.evaluate(f"{board}.querySelector('.ak-uml-joint').click()")
            page.wait("document.querySelector('#selection-details .di-title').innerText === 'jobs'")
            page.evaluate(f"""{board}.querySelector('[aria-label="web, consumer"]').click()""")
            page.wait("document.querySelector('#selection-details .di-title').innerText === 'web'")
            assert (
                page.evaluate("document.getElementById('explore-declared-interfaces').ariaPressed")
                == "true"
            )
            page.evaluate("document.getElementById('explore-architecture').click()")
            page.wait(f"!!document.querySelector({json.dumps(engine)})")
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
            page.evaluate("document.getElementById('explore-architecture').click()")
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
            page.wait(f"!!document.querySelector({json.dumps(engine)})")
            page.select_map_card(f"document.querySelector({json.dumps(engine)})")
            page.wait(
                "document.getElementById('explore-declared-interfaces')"
                ".getAttribute('aria-pressed') === 'false'",
                timeout=10,
            )
            assert "Evaluated contract · declared interfaces" not in page.evaluate(
                "document.querySelector('#selection-details').innerText"
            )
            page.wait(f"!!document.querySelector({json.dumps(engine)})")
            page.facet("declared")
            page.wait("document.querySelector('.ak-wb .react-flow__edge') !== null", timeout=10)
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            page.wait(
                "document.getElementById('explore-declared-interfaces')"
                ".getAttribute('aria-pressed') === 'true'",
                timeout=10,
            )
            page.evaluate("document.getElementById('explore-architecture').click()")
            page.wait(f"!!document.querySelector({json.dumps(engine)})")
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
            scope = "document.querySelector('#scope-breadcrumbs').textContent"
            before = page.evaluate(scope)
            page.evaluate(f"{core}.click()")
            page.wait("document.querySelector('.inspector h2')?.textContent === 'core'")
            assert page.evaluate(scope) == before
            assert (
                page.evaluate(f"{core}.parentElement.querySelector('.ak-card-open').innerText")
                == "Open"
            )
            sections = (
                "document.querySelectorAll('.inspector :is("
                '[aria-label="Consumer components"], [aria-label="Required dependencies"]'
                ") > details')"
            )
            assert page.evaluate(f"[...{sections}].map(d => d.open)") == [False] * 6
            page.evaluate(f"{core}.dispatchEvent(new MouseEvent('dblclick', {{bubbles:true}}))")
            page.wait(
                """document.querySelector('[data-id="component:engine"]') !== null""", timeout=15
            )
            page.wait(
                "document.querySelector('.studio-interface-names')?.innerText.includes('jobs')",
                timeout=15,
            )
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            board = "document.querySelector('.studio-whiteboard .ak-uml-board')"
            page.wait(f"!!{board}?.querySelector('.ak-uml-joint')", timeout=15)
            geometry = f"""Array.from(
              {board}.querySelectorAll('.react-flow__node, .react-flow__edge'),
              e => {{
                const content = e.cloneNode(true);
                content.querySelectorAll('.operation-status, .ak-uml-operation [role=status]')
                  .forEach(n => n.remove());
                return [e.dataset.id, content.textContent, e.style.transform,
                        e.style.width, e.style.height,
                        e.querySelector('path')?.getAttribute('d')];
              }})"""
            page.wait(f"{board}.querySelectorAll('.react-flow__edge').length > 0")
            explored = page.evaluate(geometry)
            page.evaluate(f"{board}.querySelector('.ak-uml-joint').click()")
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('JobToken')",
                timeout=15,
            )
            detail = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "submit" in detail and "JobResult" in detail
            page.evaluate("document.getElementById('mode-design').click()")
            card = """document.querySelector('[aria-label="engine, component"]')"""
            page.wait(f"!!{card}", timeout=15)
            page.evaluate(f"{card}.click()")
            page.evaluate(
                "[...document.querySelectorAll('.studio-seg button')]"
                ".find(b => b.textContent === 'Interface').click()"
            )
            page.wait(
                f"!!{board}?.querySelector('.ak-uml-joint') && "
                f"!!{board}.querySelector('.react-flow__edge')"
            )
            assert page.evaluate(geometry) == explored
    finally:
        proc.terminate()
        proc.wait(timeout=10)


def test_provider_choice_excludes_context_and_keeps_each_interface_separate(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "project"
    root.mkdir()
    _write_project(root)
    for path, names, binding in (
        ("web", ["remote"], "demo.web.app:render"),
        ("core/store", ["jobs", "records"], "demo.core.store.repo:save"),
    ):
        file = root / "src" / path / ".archkeel.json"
        doc = json.loads(file.read_text())
        doc["provides"] = [
            {"id": name, "operations": [{"name": "save", "binding": binding}]} for name in names
        ]
        file.write_text(json.dumps(doc))
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)
            core = """document.querySelector('[data-id="component:core"] button')"""
            page.wait(f"!!{core}")
            page.evaluate(f"{core}.dispatchEvent(new MouseEvent('dblclick', {{bubbles:true}}))")
            page.wait("""!!document.querySelector('[data-id="component:engine"]')""")
            page.wait("document.getElementById('explore-declared-interfaces')?.disabled === false")
            page.evaluate("document.getElementById('explore-declared-interfaces').click()")
            providers = """document.querySelector('[aria-label="Interface provider"]')"""
            page.wait(f"!!{providers}", timeout=10)
            assert page.evaluate(f"Array.from({providers}.options, o => o.value)") == [
                "component:engine",
                "component:store",
            ]
            for label, value in (
                ("Interface provider", "component:store"),
                ("Declared interface", "component:store:records"),
            ):
                select = f"""document.querySelector('[aria-label="{label}"]')"""
                page.wait(f"!!{select}", timeout=10)
                page.evaluate(
                    f"{select}.value = '{value}'; "
                    f"{select}.dispatchEvent(new Event('change', {{bubbles:true}}))"
                )
            page.wait(
                """!!document.querySelector('[aria-label="records, interface"]')""", timeout=10
            )
            assert page.evaluate("document.querySelectorAll('.ak-uml-classifier').length") == 1
            assert page.evaluate("document.querySelector('.di-title').innerText") == "records"
            assert page.evaluate("""!!document.querySelector('[aria-label="store, provider"]')""")
            assert page.evaluate("""!document.querySelector('[aria-label="web, consumer"]')""")
    finally:
        proc.terminate()
        proc.wait(timeout=10)


def test_changed_contract_blocks_evaluated_interfaces(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    _write_project(root)
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        contract = root / "src/core/engine/.archkeel.json"
        doc = json.loads(contract.read_text())
        doc["responsibilities"] = ["Handle changed requests."]
        contract.write_text(json.dumps(doc))
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)
            page.wait(
                "document.querySelector('.studio-workspace-tabs').innerText.includes("
                "'Contract changed. Rescan to view evaluated interfaces.')"
            )
            assert page.evaluate("document.getElementById('explore-declared-interfaces').disabled")
            assert page.evaluate("!document.querySelector('.studio-interface-names')")
    finally:
        proc.terminate()
        proc.wait(timeout=10)
