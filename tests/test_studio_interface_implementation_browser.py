# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise declaration to observed definition and source in a real snapshot."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin, scan_repo

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import query


@pytest.mark.parametrize("source_state", ["fresh", "stale", "rescan"])
def test_interface_operation_opens_evidenced_source(tmp_path: Path, monkeypatch, source_state: str):
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import allowed_op, forbidden_op\n",
        "def allowed_op():\n    return 1\ndef forbidden_op(): return 0\n",
        provider_ops(("allowed_op", None), ("forbidden_op", None), ("planned_op", "planned")),
        req(["api.allowed_op"]),
    )
    core = resolve_core_bin()
    snap, fingerprint = scan_repo(root, tmp_path / "cache", core, monkeypatch)
    assets = Path(__file__).resolve().parents[1] / "src/archkeel/cli/assets"
    with (
        _ExplorerServer(
            snap, root, 0, fingerprint=fingerprint, core=lambda: core, assets_dir=assets
        ) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "chrome", width=1440, height=1000) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, timeout=30)
                page.wait(
                    "document.querySelector('[data-id=\"component:app\"]') !== null", timeout=10
                )
                page.evaluate(
                    "document.querySelector('[data-id=\"component:app\"]')"
                    ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
                )
                page.wait(
                    "document.querySelector('[data-id=\"component:provider\"]') !== null",
                    timeout=30,
                )
                page.select_map_card("document.querySelector('[data-id=\"component:provider\"]')")
                page.evaluate("document.getElementById('explore-declared-interfaces').click()")
                page.wait(
                    "document.querySelector('#selection-details').innerText.includes('api')",
                    timeout=20,
                )
                page.evaluate(
                    "[...document.querySelectorAll('#selection-details button')]"
                    ".find(b => b.textContent.trim() === 'api').click()"
                )
                page.wait(
                    "document.querySelector('#selection-details').innerText.includes('allowed_op')",
                    timeout=10,
                )
                rows = "Array.from(document.querySelectorAll('.ak-uml-operation'))"
                page.wait(
                    f"{rows}.some(e => e.innerText.includes('allowed_op') && "
                    "e.querySelector('.operation-status')?.innerText.includes('Defined'))",
                    timeout=15,
                )
                for name, evidence in [
                    ("allowed_op", "1 site"),
                    ("forbidden_op", "! 1"),
                    ("planned_op", "Unknown"),
                ]:
                    status = page.evaluate(
                        f"{rows}.find(e => e.innerText.includes('{name}'))"
                        ".querySelector('.operation-status').innerText"
                    )
                    assert evidence in status, (name, status)
                assert (
                    page.evaluate(
                        "performance.getEntriesByType('resource')"
                        ".filter(e => e.name.includes('interface_operation=')).length"
                    )
                    == 0
                )
                details = page.evaluate("document.querySelector('#selection-details').innerText")
                assert "Implementation: observed definition" in details
                assert (
                    "Granted access sites: 1" in details
                    and "Access sites with findings: 1" in details
                )
                if source_state != "fresh":
                    (root / "src/app/provider/api.py").write_text("def allowed_op(): return 2\n")
                if source_state == "rescan":
                    newer, newer_fingerprint = scan_repo(
                        root, tmp_path / "cache", core, monkeypatch
                    )
                    before = query(
                        snap,
                        root,
                        "relationship_review",
                        {
                            "provider": "provider",
                            "interface_operation": "api.allowed_op",
                        },
                    )["interface_implementations"][0]["source_reference"]
                    after = query(
                        newer,
                        root,
                        "relationship_review",
                        {
                            "provider": "provider",
                            "interface_operation": "api.allowed_op",
                        },
                    )["interface_implementations"][0]["source_reference"]
                    assert before and before == after and newer != snap
                    fresh_source = query(newer, root, "source", {"reference": after})
                    assert any("return 2" in line for line in fresh_source["lines"])
                    server.state.snapshot = newer
                    server.state.fingerprint = newer_fingerprint
                page.evaluate(
                    "[...document.querySelectorAll('#selection-details li')]"
                    ".find(li => li.innerText.includes('allowed_op'))"
                    ".querySelector('.inspector-source-trigger').click()"
                )
                expected = (
                    "return 1" if source_state == "fresh" else "Unknown: Could not load source"
                )
                page.wait(
                    f"document.querySelector('#selection-details').innerText.includes({expected!r})",
                    timeout=10,
                )
                planned = (
                    "[...document.querySelectorAll('#selection-details li')]"
                    ".find(li => li.innerText.includes('planned_op'))"
                )
                assert "Implementation: UNKNOWN" in page.evaluate(f"{planned}.innerText")
                assert page.evaluate(
                    f"{planned}.querySelector('.inspector-source-trigger') === null"
                )
        finally:
            server.shutdown()
            running.result(timeout=3)
