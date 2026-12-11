# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A finding opens its cited source without losing the map context."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verdict import _plants, _scan

from archkeel.cli.core_explorer_http import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_finding_opens_exact_source_and_restores_map(release_core: Path, tmp_path: Path) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('.react-flow__node-card') !== null")
                    page.evaluate(
                        "document.querySelector('.react-flow__node-card "
                        ".ak-wb-card-button').click()"
                    )
                    selected = page.evaluate(
                        "document.querySelector('.react-flow__node.selected')?.dataset.id"
                    )
                    assert selected
                    viewport = page.evaluate(
                        "document.querySelector('.react-flow__viewport').style.transform"
                    )
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait(
                        "document.querySelectorAll('#verification-findings > li').length >= 2"
                    )
                    for index, key in ((0, "Enter"), (1, " ")):
                        row = f"document.querySelectorAll('#verification-findings > li')[{index}]"
                        page.evaluate(f"{row}.querySelector('summary').focus()")
                        page.press(key)
                        page.wait(f"Boolean({row}.querySelector('.source .marked'))", timeout=15)
                        state = page.evaluate(f"""(() => {{
                          const row = {row}, panel = document.querySelector('.verification-panel');
                          const line = row.querySelector('.source .marked');
                          const source = row.querySelector('.inspector-source-trigger');
                          const b = line.getBoundingClientRect(), p = panel.getBoundingClientRect();
                          return {{ text: line.textContent, label: source.textContent,
                            visible: b.top >= p.top && b.bottom <= p.bottom, height: p.height }};
                        }})()""")
                        assert state["visible"] and state["height"] >= 400, state
                        assert state["text"].startswith(state["label"].rsplit(":", 1)[1] + ":"), (
                            state
                        )
                    page.press("Escape")
                    page.wait("!document.querySelector('#verification').open")
                    page.wait(
                        "document.querySelector('.react-flow__viewport').style.transform === "
                        f"{viewport!r}"
                    )
                    assert (
                        page.evaluate(
                            "document.querySelector('.react-flow__node.selected')?.dataset.id"
                        )
                        == selected
                    )
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_finding_without_source_reference_stays_unknown(release_core: Path, tmp_path: Path) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send(
                        "Page.addScriptToEvaluateOnNewDocument",
                        source="""(() => {
                          const original = window.fetch;
                          window.sourceRequests = 0;
                          window.fetch = async (...args) => {
                            const response = await original(...args);
                            const url = new URL(args[0], location.href);
                            if (url.pathname === '/api/v1/source') window.sourceRequests++;
                            if (url.pathname !== '/api/v1/verification') return response;
                            const result = await response.json();
                            if (result.verification?.findings?.length) {
                              result.verification.findings[0].source_references =
                                result.verification.findings[0].locations.map(() => null);
                            }
                            return Response.json(result);
                          };
                        })()""",
                    )
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('[data-verif-action=violations]') !== null")
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait(
                        "document.querySelector('#verification-findings > li summary') !== null"
                    )
                    page.evaluate(
                        "document.querySelector('#verification-findings > li summary').click()"
                    )
                    row = "document.querySelector('#verification-findings > li')"
                    page.wait(f"{row}.innerText.includes('Source reference is not published.')")
                    page.wait(
                        "document.querySelector('.verification-panel')"
                        ".getBoundingClientRect().height >= 400"
                    )
                    assert page.evaluate(f"{row}.querySelector('details').open")
                    assert page.evaluate("window.sourceRequests") == 0
                    assert not page.evaluate(f"Boolean({row}.querySelector('.source .marked'))")
            finally:
                server.shutdown()
                running.result(timeout=5)
