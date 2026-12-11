# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Inspector shows the reply for the current selection only."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import populate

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


def test_a_late_evidence_reply_does_not_reach_the_next_selection(tmp_path: Path) -> None:
    (tmp_path / "a.rs").write_text("use b;\n")
    (tmp_path / "b.rs").write_text("")
    topology = {
        "version": 1,
        "complete": False,
        "components": [{"id": n, "name": n.upper(), "parent": None} for n in ("a", "b")],
        "modules": [
            {"name": "app.a", "path": "a.rs", "component": "a"},
            {"name": "app.b", "path": "b.rs", "component": "b"},
        ],
        "edges": [
            {
                "id": "model",
                "source": "app.a",
                "target": "app.b",
                "resolution": "resolved",
                "count": 1,
                "facts": [{"id": "SITE-1"}],
                "evidence": [{"path": "a.rs", "line": 1, "evidence_id": "M1"}],
            }
        ],
        "locations": {"E1": {"path": "a.rs", "line": 1}},
        "explorer": [
            {
                "language": "rust",
                "imports": [
                    {
                        "id": "I1",
                        "source_module": "app.a",
                        "target_module": "app.b",
                        "resolution": "local",
                        "evidence_class": "FACT",
                        "evidence_ids": ["E1"],
                    }
                ],
            }
        ],
    }
    snapshot = tmp_path / "stale.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.addScriptToEvaluateOnNewDocument", source=HOLD_EVIDENCE)
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"%s\"] button')"
                page.wait((tile % "component:a") + " !== null")
                page.evaluate((tile % "component:a") + ".click()")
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
                page.evaluate((tile % "component:b") + ".click()")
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
