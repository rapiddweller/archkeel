# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio and MCP show one revision of the Contract: the one on disk (AD-3207 AC-3).

Real Core, real Writer, real browser. The MCP tool is the one that agents call. It is bound to
the same repository, and the test patches the one core locator. Not claimed: the pinned snapshot of
an MCP server (an edit does not refresh it; `contract_revision` reads the tree).
"""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path

import pytest
from explorer_authoring import git_diff_files, studio_editor
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.explorer.mcp import server as explorer_mcp

B = "src/app/b/.archkeel.json"


def _mcp(root: Path) -> dict[str, Callable]:
    registered: dict[str, Callable] = {}

    class Server:
        def tool(self, operation: Callable) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._contract_tools(Server(), root, mode="live_part")
    return registered


@pytest.mark.usefixtures("studio_assets")
def test_studio_and_mcp_show_the_same_revision_after_one_write(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp(scan.root)
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            # Studio writes; MCP reads the revision that Studio shows.
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Written by Studio.")
            editor.press("ce-resp-add")
            editor.save()
            from_mcp = tools["contract_revision"]()["revision"]
            assert from_mcp[:12] in editor.text("ce-revision")
            assert git_diff_files(scan.root) == [B]
            # MCP writes; Studio reads the same revision after Reload.
            edit = {"op": "add_responsibility", "component": "b", "text": "Written by MCP."}
            done = tools["contract_edit"](from_mcp, edit)
            assert done["outcome"] == "applied" and done["authorized"] is False
            editor.press("ce-reload")
            editor.wait(
                f"document.getElementById('ce-revision').innerText.includes('{done['revision'][:12]}')"
            )
            editor.fill("ce-component", "b")
            shown = editor.text("ce-responsibilities")
            assert "Written by Studio." in shown and "Written by MCP." in shown


@pytest.mark.usefixtures("studio_assets")
def test_two_edits_from_one_revision_apply_once_from_studio_and_mcp(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp(scan.root)
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            loaded = tools["contract_revision"]()["revision"]
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Studio wins or loses.")
            editor.press("ce-resp-add")
            edit = {"op": "add_responsibility", "component": "b", "text": "MCP wins."}
            first = tools["contract_edit"](loaded, edit)
            assert first["outcome"] == "applied"
            editor.save()
            assert editor.refusal_kind() == "conflict"
            assert first["revision"][:12] in editor.text("ce-refusal")
        text = (scan.root / B).read_text(encoding="utf-8")
        assert "MCP wins." in text and "Studio wins or loses." not in text
        # The reverse order: Studio first, then MCP from the old revision is refused as stale.
        with studio_editor(scan, release_core, tmp_path / "profile2") as editor:
            old = tools["contract_revision"]()["revision"]
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Studio first.")
            editor.press("ce-resp-add")
            editor.save()
            late = tools["contract_edit"](
                old, {"op": "add_responsibility", "component": "b", "text": "MCP late."}
            )
            assert (late["outcome"], late["cause"]) == ("refused", "stale")
            assert late["revision"][:12] in editor.text("ce-revision")


@pytest.mark.usefixtures("studio_assets")
def test_an_mcp_edit_is_seen_by_studio_which_reloads_the_same_revision_and_overwrites_nothing(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp(scan.root)
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            loaded = tools["contract_revision"]()["revision"]
            revision = "document.getElementById('ce-revision').dataset.revision"
            assert editor.page.evaluate(revision) == loaded
            # Live refresh applies a clean tree automatically. A local edit requires review.
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Unsaved in Studio.")
            editor.press("ce-resp-add")
            assert "1 pending edit." in editor.pending()
            edit = {"op": "add_responsibility", "component": "b", "text": "Written by MCP."}
            done = tools["contract_edit"](loaded, edit)
            assert done["outcome"] == "applied"
            disk = tools["contract_revision"]()["revision"]
            assert disk == done["revision"] != loaded
            editor.page.evaluate("window.dispatchEvent(new Event('focus'))")
            editor.wait("document.getElementById('ce-changed') !== null")
            assert disk[:12] in editor.text("ce-changed")
            assert editor.page.evaluate(revision) == loaded
            assert loaded[:12] in editor.text("ce-revision")
            assert "Written by MCP." not in editor.text("ce-responsibilities")
            editor.press("ce-reload-changed")
            editor.wait("document.getElementById('review-accept') !== null")
            assert editor.page.evaluate(revision) == loaded
            assert "Unsaved in Studio." in editor.page.evaluate(
                "document.querySelector('.design-review').innerText"
            )
            editor.press("review-accept")
            editor.wait("document.getElementById('ce-changed') === null")
            assert editor.page.evaluate(revision) == disk
            assert disk[:12] in editor.text("ce-revision")
            assert "1 pending edit." in editor.pending()
            editor.fill("ce-component", "b")
            assert "Written by MCP." in editor.text("ce-responsibilities")
            assert tools["contract_revision"]()["revision"] == disk
            assert git_diff_files(scan.root) == [B]


@pytest.mark.usefixtures("studio_assets")
def test_external_mcp_revision_is_detected_automatically_without_rescan_or_overwrite(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Visible Studio detects external MCP edits within seconds via `/api/v1/contract/revision`,
    without triggering rescan or overwriting pending local edits, and Reload refreshes cleanly."""
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp(scan.root)
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            # Stage a pending local edit before the external MCP change arrives.
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Pending local edit.")
            editor.press("ce-resp-add")
            assert "1 pending edit." in editor.text("ce-pending")
            editor.page.evaluate(
                "window.__revReads = 0; window.__treeReads = 0; window.__rescans = 0;"
                " const real = window.fetch.bind(window);"
                " window.fetch = (url, init) => {"
                " const path = new URL(String(url), location.href).pathname;"
                " if (path === '/api/v1/contract/revision') window.__revReads += 1;"
                " else if (path === '/api/v1/contract') window.__treeReads += 1;"
                " else if (path.includes('/rescan')) window.__rescans += 1;"
                " return real(url, init); };"
            )
            loaded = tools["contract_revision"]()["revision"]
            edit = {"op": "add_responsibility", "component": "b", "text": "Written by MCP."}
            done = tools["contract_edit"](loaded, edit)
            assert done["outcome"] == "applied"
            # Without focus or clicks, the lightweight revision check detects the MCP write.
            editor.wait("document.getElementById('ce-changed') !== null", timeout=10)
            assert done["revision"][:12] in editor.text("ce-changed")
            assert (
                editor.page.evaluate(
                    "document.querySelector('.studio-freshness').dataset.snapshotKind"
                )
                == "historical"
            )
            assert editor.page.evaluate("window.__revReads >= 1")
            assert editor.page.evaluate("window.__treeReads") == 0
            assert editor.page.evaluate("window.__rescans") == 0
            assert (
                editor.page.evaluate("document.getElementById('ce-revision').dataset.revision")
                == loaded
            )
            assert "1 pending edit." in editor.text("ce-pending")
            # A dirty reload must show the exact base and pending edits before replacing the base.
            editor.press("ce-reload")
            editor.wait("document.getElementById('review-accept') !== null")
            content = editor.page.evaluate("document.querySelector('.design-review').innerText")
            assert loaded[:12] in content and done["revision"][:12] in content
            assert "Written by MCP." in content and "Pending local edit." in content
            assert loaded[:12] in editor.text("ce-revision")
            # Cancel while the confirmation read is outstanding. It cannot change the base.
            editor.page.evaluate(
                "const fetchNow = window.fetch; window.fetch = (url, init) => {"
                " if (!String(url).includes('/contract/revision')) return fetchNow(url, init);"
                " window.fetch = fetchNow; return new Promise(resolve => {"
                " window.finishReview = () => resolve(fetchNow(url, init)); }); };"
            )
            editor.press("review-accept")
            editor.page.evaluate("document.querySelector('.design-review footer button').click()")
            editor.page.evaluate("window.finishReview()")
            editor.wait("document.querySelector('.design-review') === null")
            editor.press("ce-reload")
            editor.wait("document.getElementById('review-accept') !== null")
            assert loaded[:12] in editor.text("ce-revision")
            editor.press("review-accept")
            wanted = json.dumps(done["revision"])
            editor.wait(f"document.getElementById('ce-revision').dataset.revision === {wanted}")
            editor.wait("document.getElementById('ce-changed') === null")
            assert editor.page.evaluate("window.__treeReads") == 2
            assert editor.page.evaluate("window.__rescans") == 0
            assert "1 pending edit." in editor.text("ce-pending")
            editor.fill("ce-component", "b")
            assert "Written by MCP." in editor.text("ce-responsibilities")
