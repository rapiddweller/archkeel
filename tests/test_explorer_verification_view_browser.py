# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Studio verification view shows the published result: real core, snapshot, query, page.

A shop with proven violations and an unmeasured `eval` shows a FAIL beside an UNKNOWN. A changed
tree makes the same snapshot historical. Not claimed: the diagram highlight (it needs the component
ids of the map and the findings to be equal; the pairs are tested in `tests/ts/verification_model`).
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verdict import ENTITIES, EVAL_LINE, _plants, _scan

from archkeel.cli.core_explorer_http import _ExplorerServer

PANEL = "document.querySelector('#verification-status')?.dataset.status"


@pytest.mark.usefixtures("studio_assets")
def test_the_view_shows_a_fail_beside_an_unknown_and_goes_historical(
    release_core: Path, tmp_path: Path
) -> None:
    files = _plants()
    files[ENTITIES] = files[ENTITIES] + EVAL_LINE
    with _scan(release_core, tmp_path / "cache", files) as scan:
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(f"{PANEL} === 'FAIL'", timeout=15)
                assert (
                    page.evaluate("document.getElementById('verification-kind').dataset.kind")
                    == "current"
                )
                counts = page.evaluate(
                    "[...document.querySelectorAll('#verification-counts li')]"
                    ".map(li => li.dataset.verdict + ':' + li.textContent.split(': ')[1])"
                )
                assert {row.split(":")[0] for row in counts} == {
                    "PASS",
                    "CONDITIONAL_PASS",
                    "UNKNOWN",
                    "FAIL",
                }
                assert int(dict(row.split(":") for row in counts)["FAIL"]) >= 1
                assert int(dict(row.split(":") for row in counts)["UNKNOWN"]) >= 1
                assert (
                    page.evaluate("document.querySelectorAll('#verification-findings li').length")
                    >= 1
                )
                assert (
                    page.evaluate("document.querySelectorAll('#verification-unknown li').length")
                    >= 1
                )
                # A verdict filter keeps the section of that verdict only.
                page.evaluate(
                    "const select = document.getElementById('verification-verdict');"
                    "select.value = 'UNKNOWN';"
                    "select.dispatchEvent(new Event('change', { bubbles: true }))"
                )
                page.wait("document.querySelector('[aria-label=\"Findings\"]').hidden", timeout=5)
                assert not page.evaluate(
                    "document.querySelector('[aria-label=\"Undecided rules\"]').hidden"
                )
                # A changed tree: a new load of the page reads the same snapshot as historical.
                (scan.root / ENTITIES).write_text("# changed after the scan\n", encoding="utf-8")
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(
                    "document.getElementById('verification-kind')?.dataset.kind === 'historical'",
                    15,
                )
                assert "not proven" in page.evaluate(
                    "document.getElementById('verification-kind').textContent"
                )
            finally:
                server.shutdown()
                running.result(timeout=5)
