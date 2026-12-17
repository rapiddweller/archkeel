# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe real local MCP edits from the Studio revision endpoint."""

import asyncio
import http.client
import json
from pathlib import Path
from threading import Thread

import pytest
from mcp_support import client_for, make_repo

from archkeel.explorer.http.server import _ExplorerServer


@pytest.mark.usefixtures("studio_assets")
def test_only_confirmed_mcp_edits_have_receipts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cache = tmp_path / "cache"
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    root = tmp_path / "repo"
    make_repo(root)
    server = _ExplorerServer(tmp_path / "unused", root, 0, core=lambda: release_core)
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()

    def poll() -> dict[str, object]:
        conn = http.client.HTTPConnection("127.0.0.1", server.server_port, timeout=10)
        try:
            conn.request("GET", "/api/v1/contract/revision")
            value = json.loads(conn.getresponse().read())
            assert value["authorized"] is False
            return value["activity"]
        finally:
            conn.close()

    async def drive() -> None:
        assert poll() == {"connected": [], "receipts": []}
        async with client_for(root, cache, "--target") as client:
            await client.list_tools()
            assert poll()["connected"] == ["fastmcp"]
            base = (await client.call_tool("contract_revision", {})).structured_content["revision"]
            args = {
                "expected_revision": base,
                "edit": {
                    "op": "add_responsibility",
                    "component": "a",
                    "text": "No text in receipts.",
                },
            }
            saved = (await client.call_tool("contract_edit", args)).structured_content
            assert saved["outcome"] == "applied"
            assert (await client.call_tool("contract_edit", args)).structured_content[
                "cause"
            ] == "stale"
            assert poll()["receipts"] == [
                {
                    "client": "fastmcp",
                    "before": base,
                    "after": saved["revision"],
                    "operation": "add_responsibility",
                    "component": "a",
                }
            ]

    try:
        asyncio.run(drive())
    finally:
        server.shutdown()
        server.server_close()
        thread.join()


def test_connections_expire_per_worktree_and_do_not_authorize(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.explorer.query import activity as presence

    root = tmp_path / "left"
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    empty = {"connected": [], "receipts": []}
    assert presence.activity(root) == empty
    with presence.Connection(root, "test").lease():
        assert presence.activity(tmp_path / "right") == empty
        assert presence.activity(root) == {"connected": ["test"], "receipts": []}
        now = presence.time.time()
        monkeypatch.setattr(presence.time, "time", lambda: now + 16)
        assert presence.activity(root) == empty
    monkeypatch.setenv("XDG_CACHE_HOME", str(root))
    assert presence.activity(root) is None
    assert not root.exists()


@pytest.mark.usefixtures("studio_assets")
def test_studio_shows_receipt_and_measured_consumers_then_refreshes_impact(
    tmp_path: Path, release_core: Path
) -> None:
    from explorer_authoring import studio_editor
    from test_explorer_verification_view_browser import _clean_project, _explore_scan

    root = _clean_project(tmp_path / "p")
    cache = tmp_path / "cache"

    async def drive() -> None:
        async with client_for(root, cache, "--target") as client:
            base = (await client.call_tool("contract_revision", {})).structured_content
            with _explore_scan(release_core, cache, root) as scan:
                with studio_editor(scan, release_core, tmp_path / "profile") as editor:
                    editor.press("mode-design")
                    editor.wait("document.querySelector('.design-online') !== null", 10)
                    assert "fastmcp" in editor.page.evaluate(
                        "document.getElementById('design-activity').title"
                    )
                    # Hold the changed tree after the revision poll. Rescan must not race
                    # an Auto Arrange that still targets the previous Writer revision.
                    editor.page.evaluate(
                        "const realFetch = window.fetch;"
                        "window.fetch = async (url, init) => {"
                        " if (String(url) === '/api/v1/contract')"
                        "   await new Promise(resolve => { window.releaseTree = resolve });"
                        " return realFetch(url, init); };"
                    )
                    answer = (
                        await client.call_tool(
                            "contract_edit",
                            {
                                "expected_revision": base["revision"],
                                "edit": {
                                    "op": "add_responsibility",
                                    "component": "b",
                                    "text": "Supply values to readers.",
                                },
                            },
                        )
                    ).structured_content
                    assert answer["outcome"] == "applied"
                    editor.press("studio-check-revision")
                    editor.wait("typeof window.releaseTree === 'function'", 10)
                    assert editor.page.evaluate(
                        "document.getElementById('studio-rescan-source') === null"
                    )
                    editor.page.evaluate("window.fetch = realFetch; window.releaseTree()")
                    editor.wait("document.querySelector('.ak-change-changed') !== null", 10)
                    editor.press("design-activity")
                    editor.wait(
                        "document.querySelector('#contract-changes').innerText"
                        ".includes('fastmcp · add responsibility')",
                        10,
                    )
                    editor.page.evaluate(
                        "document.querySelector('#contract-changes button[aria-pressed]').click()"
                    )
                    editor.wait("document.querySelector('.design-impact') !== null", 10)
                    evidence = "document.querySelector('.design-impact')?.innerText"
                    assert scan.snapshot.stem[:10] in editor.page.evaluate(evidence)
                    assert "src/app/a/__init__.py:1" in editor.page.evaluate(evidence)
                    editor.page.evaluate(
                        "document.querySelector('.design-impact .inspector-source-trigger').click()"
                    )
                    editor.wait(
                        "document.querySelector('.design-impact .marked')?.innerText"
                        ".includes('from app.b import value')",
                        10,
                    )
                    editor.press("studio-rescan-source")
                    editor.wait(
                        f"{evidence}?.includes('fresh') && "
                        f"!{evidence}.includes('{scan.snapshot.stem[:10]}')",
                        20,
                    )

    asyncio.run(drive())
