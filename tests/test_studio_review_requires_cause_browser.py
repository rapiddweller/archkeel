# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser E2E test for #2643: the Studio finding list tells a denied member from a missing port."""

from __future__ import annotations

import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_review_query import scan_repo
from test_studio_review_comparison_browser import write_review_repo

from archkeel.cli.core_explorer_http import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")


def _finding_texts(
    tmp_path: Path, release_core: Path, mp: pytest.MonkeyPatch, runner: str, obligation: bool
) -> dict[str, str]:
    """Scan a repo with one `REQUIRES` rule and return the finding text by `requires_cause`."""
    root = tmp_path / "repo"
    write_review_repo(root)
    (root / "src" / "app" / "runtime" / "runner.py").write_text(runner, encoding="utf-8")
    node_file = root / ".archkeel.json"
    doc = json.loads(node_file.read_text(encoding="utf-8"))
    doc["rules"] = [rule for rule in doc["rules"] if rule["id"] == "REQUIRES"]
    node_file.write_text(json.dumps(doc), encoding="utf-8")
    if obligation:
        grant_file = root / "src" / "app" / "runtime" / ".archkeel.json"
        grants = json.loads(grant_file.read_text(encoding="utf-8"))
        grants["requires"][0]["obligation"] = "required"
        grant_file.write_text(json.dumps(grants), encoding="utf-8")
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, mp)
    server = _ExplorerServer(snap, root, 0, fingerprint=fp, core=lambda: release_core)
    with (
        server,
        ThreadPoolExecutor() as pool,
        browser(tmp_path / "chrome", width=1440, height=1200) as page,
    ):
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, timeout=30)
            app_btn = '[data-id="component:app"] .ak-wb-card-button'
            page.wait(f"document.querySelector({json.dumps(app_btn)}) !== null", timeout=15)
            page.evaluate(
                f"document.querySelector({json.dumps(app_btn)})"
                ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
            )
            page.facet("declared")
            page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=20)
            page.evaluate(
                "(() => { const e = [...document.querySelectorAll('.react-flow__edge')]"
                ".find(el => (el.getAttribute('aria-label') || '')"
                ".toLowerCase().includes('runtime')); e.focus(); })()"
            )
            page.press("Enter")
            page.inspect_line()
            review = "document.querySelector('#selection-details .inspector-review') !== null"
            page.wait(review, timeout=15)
            page.wait("document.querySelector('[data-finding-id]') !== null", timeout=15)
            rows = page.evaluate(
                "[...document.querySelectorAll('[data-finding-id]')].map(el => "
                "[el.getAttribute('data-requires-cause'), el.innerText])"
            )
            return {kind: text for kind, text in rows}
        finally:
            server.shutdown()
            running.result(timeout=10)


def test_studio_finding_list_names_a_denied_member_and_a_missing_port(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """#2643: the two REQUIRES causes read differently, each with the grant to edit."""
    # Two uses: `secret_admin` has no port and `Handle.secret` is no member.
    runner = (
        "from app.io.store.api import secret_admin, Handle\n\n"
        "def run(handle: Handle) -> str:\n"
        "    secret_admin()\n"
        "    return handle.secret()\n"
    )
    by_kind = _finding_texts(tmp_path, release_core, monkeypatch, runner, obligation=False)
    assert set(by_kind) == {"denied_member", "missing_port"}
    assert "dependency member access not granted" in by_kind["denied_member"]
    assert (
        "Add the member `secret` of the type `Handle` to `uses` in the grant "
        "`requires.io` of the component `runtime`." in by_kind["denied_member"]
    )
    assert "missing dependency port" in by_kind["missing_port"]
    assert "Add a port of `io`" in by_kind["missing_port"]


def test_studio_finding_list_names_an_unused_required_grant(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The grant is required and the code never uses it: no port is missing."""
    runner = "def run() -> None:\n    pass\n"
    by_kind = _finding_texts(tmp_path, release_core, monkeypatch, runner, obligation=True)
    assert set(by_kind) == {"unused_required_grant"}
    text = by_kind["unused_required_grant"]
    assert "required dependency grant has no observed use" in text
    assert "Use it, or drop `obligation`." in text
    assert "port" not in text
