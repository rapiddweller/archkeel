# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An outgoing call row shows what was called and where, also when the target is unresolved."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import pytest
from explorer_support import browser
from studio_dataset import READY

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


def _calls_text(tmp_path: Path, located: bool) -> str:
    (tmp_path / "src/a").mkdir(parents=True)
    (tmp_path / "src/a/main.py").write_text("def f():\n    pass\n    dynamic()\n")
    call: dict[str, Any] = {
        "id": "unknown-call",
        "source_definition_id": "function",
        "source_module": "a.main",
        "expression": "dynamic()",
        "targets": [],
        "status": "unresolved",
        "candidates_truncated": False,
        "evidence_ids": ["E1"] if located else [],
    }
    topology = {
        "version": 1,
        "components": [{"id": "A", "name": "A", "parent": None}],
        "modules": [{"name": "a.main", "path": "src/a/main.py", "component": "A"}],
        "edges": [],
        "locations": {"E1": {"path": "src/a/main.py", "line": 3}},
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": "function",
                        "kind": "function",
                        "module": "a.main",
                        "qualified_name": "a.main.f",
                        "evidence_ids": [],
                    }
                ],
                "calls": [call],
            }
        ],
    }
    snapshot = tmp_path / "calls.sqlite"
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
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                page.wait((card % "component:A") + " !== null")
                page.evaluate((card % "component:A") + ".focus()")
                page.press("Enter")
                module = "document.querySelector('[data-id=\"module:a.main\"] .ak-wb-card-button')"
                page.wait(module + " !== null")
                page.evaluate(module + ".focus()")
                page.press("Enter")
                function = "document.querySelector('.ak-wb-card [aria-label$=\"function\"]')"
                page.wait(function + " !== null")
                page.evaluate(function + ".click()")
                page.wait("document.querySelector('#selection-details h2')?.textContent === 'f'")
                for pattern in ("Observed calls", "Outgoing Call", "unresolved target"):
                    page.evaluate(
                        "[...document.querySelectorAll('#selection-details summary')]"
                        f".filter(s => s.textContent.includes({pattern!r})).forEach(s => s.click())"
                    )
                    page.wait("new Promise(resolve => setTimeout(() => resolve(true), 1200))")
                return str(page.evaluate("document.querySelector('#selection-details').innerText"))
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_an_unresolved_call_row_shows_the_expression_and_the_site(tmp_path: Path) -> None:
    text = _calls_text(tmp_path, located=True)
    assert "dynamic()" in text, text
    assert "src/a/main.py:3" in text, text


def test_a_call_row_without_a_site_says_so(tmp_path: Path) -> None:
    text = _calls_text(tmp_path, located=False)
    assert "dynamic()" in text and "This relation has no indexed source location." in text, text
