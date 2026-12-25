# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verification findings navigate to the affected map elements."""

import json
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verdict import _plants, _scan
from test_explorer_verification_view_browser import PANEL

from archkeel.explorer.http.server import _ExplorerServer


@contextmanager
def _explorer_page(scan: Any, profile: Path) -> Iterator[Any]:
    server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
    with server, ThreadPoolExecutor() as pool, browser(profile) as page:
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, 60)
            # The verdict strip has its own request. It can arrive after the map.
            page.wait("document.querySelector('[data-verif-action=violations]') !== null")
            yield page
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_a_finding_navigates_to_its_components_and_the_violating_edge_is_drawn(
    release_core: Path, tmp_path: Path
) -> None:
    """Real core: the ids of the finding and the ids of the map are the same elements."""
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        findings = scan.ask("verification", limit=50)["verification"]["findings"]
        row = next(finding for finding in findings if finding["rule"] == "DEP-MODEL-NO-STORE")
        assert (row["source_element"], row["target_element"]) == (
            "component:model",
            "component:store",
        )
        assert row["source_module_element"] == "module:shop.model.entities"
        location = row["locations"][0]
        assert location["path"] == "shop/model/entities.py" and location["line"] == 11
        map_ids = {
            item["id"] for item in scan.ask("map", parent="system", view="components")["items"]
        }
        assert {row["source_element"], row["target_element"]} <= map_ids
        with _explorer_page(scan, tmp_path / "profile") as page:
            transform = "document.querySelector('.react-flow__viewport').style.transform"
            for facet in ("structure", "imports"):
                page.facet(facet)
                page.wait(
                    "document.querySelector('#map-facets select').value === " + json.dumps(facet)
                )
                page.wait(READY)
                page.wait("document.querySelector('.react-flow__node') !== null", timeout=15)
                painted = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"
                page.evaluate(painted)
                before_pan = page.evaluate(transform)
                point = page.evaluate(
                    "(() => { const r = document.querySelector('.react-flow__pane')"
                    ".getBoundingClientRect(); return {x: r.left + 30, y: r.top + 30}; })()"
                )
                page.send("Input.dispatchMouseEvent", type="mouseMoved", **point)
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mousePressed",
                    **point,
                    button="left",
                    buttons=1,
                    clickCount=1,
                )
                moved = {"x": point["x"] + 45, "y": point["y"] + 30}
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mouseMoved",
                    **moved,
                    button="left",
                    buttons=1,
                )
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mouseReleased",
                    **moved,
                    button="left",
                    clickCount=1,
                )
                page.wait(f"{transform} !== {before_pan!r}")
                page.evaluate(painted)
                scale = f"new DOMMatrix({transform}).a"
                panned_zoom = page.evaluate(scale)
                page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
                page.wait(f"{scale} > {panned_zoom}", timeout=5)
                before = page.evaluate(transform)
                page.evaluate("document.querySelector('[data-verif-action=violations]').click()")
                page.wait("document.querySelector('#verification').open")
                saved_zoom = page.evaluate(scale)
                page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
                page.wait(f"{scale} > {saved_zoom}", timeout=5)
                page.evaluate("document.querySelector('.verification-close-btn').click()")
                page.wait("!document.querySelector('#verification').open")
                page.wait(f"{transform} === {before!r}", timeout=5)
            # The violation is an import: the Imports facet draws it, in the fail colour.
            page.facet("imports")
            drawn = "document.querySelectorAll('.react-flow__edge.ak-wb-edge-violation')"
            page.wait(f"{drawn}.length >= 1", timeout=20)
            # The edge is drawn in the fail colour: its stroke is the colour of `--fail`.
            stroke = page.evaluate(
                "getComputedStyle(document.querySelector("
                "'.ak-wb-edge-violation .react-flow__edge-path')).stroke"
            )
            fail = page.evaluate(
                "(() => { const probe = document.createElement('span');"
                "probe.style.color = 'var(--fail)';"
                "document.querySelector('.studio-shell').append(probe);"
                "const color = getComputedStyle(probe).color;"
                "probe.remove(); return color; })()"
            )
            assert stroke == fail != ""
            edges = ".react-flow__edge[role=button]"
            page.wait(f"document.querySelectorAll('{edges}').length >= 2", timeout=10)
            for index, key, code, number in ((0, "Enter", "Enter", 13), (1, " ", "Space", 32)):
                page.evaluate(f"document.querySelectorAll('{edges}')[{index}].focus()")
                for action in ("keyDown", "keyUp"):
                    page.send(
                        "Input.dispatchKeyEvent",
                        type=action,
                        key=key,
                        code=code,
                        windowsVirtualKeyCode=number,
                        nativeVirtualKeyCode=number,
                    )
                page.wait(
                    f"document.querySelectorAll('{edges}')[{index}]"
                    ".getAttribute('aria-selected') === 'true'",
                    timeout=10,
                )
            page.wait("!!document.querySelector('[data-verif-action=violations]')", timeout=10)
            before = page.evaluate(
                "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
            )
            viewport = page.evaluate(
                "document.querySelector('.react-flow__viewport').style.transform"
            )
            page.evaluate(
                "document.querySelector('[data-verif-action=violations]')"
                ".closest('details').open = true"
            )
            page.evaluate(
                "document.querySelector('[data-verif-action=violations]').focus(); "
                "document.activeElement.click()"
            )
            page.wait("document.querySelector('#verification').open", timeout=10)
            after = page.evaluate(
                "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
            )
            assert after >= before * 0.8, (before, after)
            page.evaluate("document.querySelector('.verification-close-btn').click()")
            page.wait("!document.querySelector('#verification').open", timeout=10)
            page.wait("document.activeElement?.dataset.verifAction === 'violations'", timeout=10)
            page.wait(
                f"document.querySelector('.react-flow__viewport').style.transform === {viewport!r}",
                timeout=10,
            )
            page.evaluate("document.querySelector('[data-verif-action=violations]').click()")
            page.wait(f"{PANEL} === 'FAIL'", timeout=15)
            row = (
                "[...document.querySelectorAll('#verification-findings li')]"
                ".find(li => li.dataset.rule === 'DEP-MODEL-NO-STORE')"
            )

            def click(label: str) -> None:
                page.evaluate(
                    f"{row}.querySelectorAll('button').forEach("
                    f"b => b.textContent.startsWith({label!r}) && b.click())"
                )

            # The dependency: the inspector shows the selected edge between the two components.
            click("Dependency")
            page.wait(
                "(document.querySelector('#selection-details')?.innerText ?? '')"
                ".includes('model') && document.querySelector('#selection-details')"
                ".innerText.includes('store')",
                timeout=10,
            )
            page.wait(
                "[...document.querySelectorAll('.react-flow__edge[aria-selected=true]')]"
                ".some(edge => edge.getAttribute('aria-label')?.includes('model') && "
                "edge.getAttribute('aria-label')?.includes('store'))",
                timeout=10,
            )
            # The finding opens the exact source line it cites.
            page.evaluate(f"{row}.querySelector('.inspector-source-trigger').click()")
            page.wait(
                f"{row}.querySelector('.source pre .marked')?.textContent.startsWith('11:')",
                timeout=10,
            )
            assert (
                page.evaluate(f"{row}.querySelector('.source h2').textContent") == location["path"]
            )
            # The source location: the inspector shows the module that holds the import.
            click("Source")
            page.wait(
                "document.querySelector('#selection-details h2')?.textContent.includes('entities')",
                timeout=10,
            )
            # The component: the scope of `model` opens.
            click("model")
            page.wait(
                "document.querySelector('#scope-breadcrumbs')?.innerText.endsWith('model')",
                timeout=10,
            )


@pytest.mark.usefixtures("studio_assets")
def test_closing_the_panel_restores_the_view_that_was_on_screen_when_it_opened(
    release_core: Path, tmp_path: Path
) -> None:
    """React Flow reports a move one task after it draws it. A fast open keeps the drawn view."""
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _explorer_page(scan, tmp_path / "profile") as page:
            page.facet("imports")
            page.wait(READY)
            transform = "document.querySelector('.react-flow__viewport').style.transform"
            page.wait("document.querySelector('.react-flow__node') !== null", timeout=15)
            before = page.evaluate(transform)
            # One task: the zoom is drawn and the panel opens before React Flow reports the zoom.
            page.evaluate(
                "document.querySelector('[aria-label=\"Zoom In\"]').click();"
                "document.querySelector('[data-verif-action=violations]').click()"
            )
            page.wait("document.querySelector('#verification').open", timeout=10)
            page.wait(f"{transform} !== {before!r}", timeout=10)
            zoomed = page.evaluate(transform)
            page.evaluate("document.querySelector('.verification-close-btn').click()")
            page.wait("!document.querySelector('#verification').open", timeout=10)
            page.wait(f"{transform} === {zoomed!r}", timeout=10)


@pytest.mark.usefixtures("studio_assets")
def test_closing_the_panel_leaves_a_later_focus_alone(release_core: Path, tmp_path: Path) -> None:
    """The panel gives the focus back to its button. It must not take it from a newer choice."""
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _explorer_page(scan, tmp_path / "profile") as page:
            page.facet("imports")
            edge = "document.querySelector('.react-flow__edge[role=button]')"
            page.wait(f"{edge} !== null", timeout=20)
            page.evaluate("document.querySelector('[data-verif-action=violations]').click()")
            page.wait("document.querySelector('#verification').open", timeout=10)
            # One task: the panel closes and the focus moves on before the next frame.
            focused = page.evaluate(
                "(async () => { document.querySelector('.verification-close-btn').click();"
                "for (let i = 0; i < 20; i++) await Promise.resolve();"
                "const returned = document.activeElement?.dataset.verifAction;"
                f"const edge = {edge}; edge.focus();"
                "await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));"
                "return [returned, document.activeElement === edge]; })()"
            )
            assert focused == ["violations", True]
