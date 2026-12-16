# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Choosing a search result moves the map to it, and selects it when it has no scope of its own."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import pytest
from explorer_support import Browser, browser
from studio_dataset import READY

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")

CURRENT = "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
CRUMBS = "document.getElementById('scope-breadcrumbs').textContent"
HEADING = "document.querySelector('#selection-details h2')?.textContent"


def _topology() -> dict[str, Any]:
    return {
        "version": 1,
        "components": [
            {"id": "A", "name": "Alpha", "parent": None},
            {"id": "B", "name": "Bravo", "parent": None},
        ],
        "modules": [
            {"name": "a.main", "path": "src/a/main.py", "component": "A"},
            {"name": "b.main", "path": "src/b/main.py", "component": "B"},
        ],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": "zeta",
                        "kind": "function",
                        "module": "a.main",
                        "qualified_name": "a.main.zeta",
                        "evidence_ids": [],
                    }
                ],
            }
        ],
    }


def _search_and_choose(tmp_path: Path, text: str, check: Any, row: str | None = None) -> None:
    for file in ("src/a/main.py", "src/b/main.py"):
        (tmp_path / file).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / file).write_text("def zeta():\n    pass\n")
    snapshot = tmp_path / "search.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, _topology(), tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                assert page.evaluate(CURRENT) == "System"
                page.evaluate(
                    "(() => { const input = document.getElementById('search');"
                    f" input.value = {text!r};"
                    " document.getElementById('search-form').requestSubmit(); })()"
                )
                page.wait("document.querySelector('.studio-search-results li button') !== null")
                if row is not None:
                    shown = "document.querySelector('.studio-search-results li small').textContent"
                    assert page.evaluate(shown) == row
                page.evaluate("document.querySelector('.studio-search-results li button').click()")
                check(page)
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_a_function_result_becomes_the_scope_and_is_selected(tmp_path: Path) -> None:
    def check(page: Browser) -> None:
        page.wait(f"{READY} && {CRUMBS} === 'System/Alpha/a.main/zeta'")
        page.wait(f"{HEADING} === 'zeta'")

    # The short name alone does not say which of several equal names a row is.
    _search_and_choose(tmp_path, "zeta", check, "function · a.main.zeta")


def test_a_component_result_opens_that_component(tmp_path: Path) -> None:
    def check(page: Browser) -> None:
        page.wait(f"{READY} && {CURRENT} === 'Bravo'")

    _search_and_choose(tmp_path, "Bravo", check)
