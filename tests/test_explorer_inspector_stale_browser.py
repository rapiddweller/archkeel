# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Inspector shows the reply for the current selection only."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_map_browser import published_import_fixture

from archkeel.explorer.http.server import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")

HOLD_EVIDENCE = """(() => {
    const fetchPage = window.fetch;
    window.fetch = async (input, ...options) => {
        const url = new URL(input, location.href);
        if (url.pathname === '/api/v1/evidence' && window.holdEvidence) {
            await new Promise(resolve => { window.releaseEvidence = resolve; });
        }
        return fetchPage(input, ...options);
    };
})()"""


def test_a_late_evidence_reply_does_not_reach_the_next_selection(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = published_import_fixture(tmp_path, native_schema, model=True)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.addScriptToEvaluateOnNewDocument", source=HOLD_EVIDENCE)
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"%s\"] button')"
                page.wait((tile % "component:a") + " !== null")
                page.select_map_card(tile % "component:a")
                page.wait(
                    "document.querySelector('#selection-details')?.textContent.includes('Outgoing')"
                )
                page.evaluate("window.holdEvidence = true")
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-connections > summary')][0].click()"
                )
                page.wait("document.querySelectorAll('.inspector-relation > summary').length > 0")
                page.evaluate("document.querySelector('.inspector-relation > summary').click()")
                page.wait("typeof window.releaseEvidence === 'function'")
                page.select_map_card(tile % "component:b")
                page.wait("document.querySelector('#selection-details h2')?.textContent === 'B'")
                page.evaluate("window.holdEvidence = false; window.releaseEvidence()")
                page.wait("new Promise(resolve => setTimeout(() => resolve(true), 500))")
                details = page.evaluate("document.querySelector('#selection-details').textContent")
                assert "a.rs:1" not in details, details
                heading = page.evaluate(
                    "document.querySelector('#selection-details h2').textContent"
                )
                assert heading == "B"
        finally:
            server.shutdown()
            running.result(timeout=5)
