# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check published call facts in saved story playback."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser

from archkeel.explorer.http import server as core_explorer_http

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_saved_story_shows_original_call_facts_and_missing_evidence(
    tmp_path: Path, monkeypatch
) -> None:
    story = {
        "snapshot": "db",
        "id": "calls",
        "title": "Call facts",
        "chapters": [],
        "coverage": {},
        "steps": [
            {"node": "app.start", "status": "recorded"},
            {
                "node": "app.complete",
                "status": "resolved",
                "calls": [
                    {
                        "id": "relation:call:one",
                        "fact_id": "original-call-one",
                        "source": "definition:start",
                        "target": "definition:complete",
                        "kind": "call",
                        "resolution": "resolved",
                        "expression": "complete()",
                        "provenance": "observed",
                        "evidence_class": "FACT",
                        "source_file": {"kind": "observed", "id": "source-file-one"},
                        "binding_import_id": "import-one",
                        "candidate_count": 7,
                        "candidates_truncated": True,
                        "evidence": [{"path": "app.py", "line": 4, "reference": "call-site"}],
                    },
                    {
                        "id": "relation:call:two",
                        "fact_id": "original-call-two",
                        "source": "definition:start",
                        "target": "definition:complete",
                        "kind": "call",
                        "resolution": "resolved",
                        "expression": "complete()",
                        "source_file": {"kind": "ambiguous"},
                        "binding_import_id": "import-two",
                        "candidate_count": 2,
                        "candidates_truncated": False,
                    },
                ],
            },
            {
                "node": "app.partial",
                "status": "resolved",
                "calls": [
                    {
                        "id": "relation:call:partial",
                        "fact_id": "original-call-partial",
                        "source": "definition:complete",
                        "target": "definition:partial",
                        "kind": "call",
                        "resolution": "resolved",
                        "binding_import_id": None,
                        "candidates_truncated": False,
                    },
                    {
                        "id": "relation:call:not-observed",
                        "fact_id": "original-call-not-observed",
                        "source": "definition:complete",
                        "target": "definition:partial",
                        "kind": "call",
                        "resolution": "resolved",
                        "source_file": {"kind": "not_observed"},
                    },
                ],
            },
            {
                "node": "app.missing",
                "status": "unknown",
                "external": [
                    {"system": key, "status": "claim", "direction": "reads", "evidence": []}
                    for key in ("postgresql", "mongodb", "redis")
                ],
            },
            {
                "node": "app.publish",
                "status": "claim",
                "external": [
                    {
                        "system": "queue",
                        "status": "observed_call",
                        "direction": "writes",
                        "binding": "external",
                        "evidence": [{}],
                        "direction_evidence": [{}],
                    }
                ],
            },
        ],
    }

    def query(_path, _root, operation, args, **options):
        if operation == "overview":  # Studio reads the artifact kind once at start
            return {"artifact": {"kind": "verification"}}
        assert operation == "source" and args["reference"] == "call-site"
        return {
            "path": "app.py",
            "start": 1,
            "line": 4,
            "lines": ["", "", "", "complete()"],
            "truncated_lines": [],
        }

    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", query)
    with core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile") as page:
                    page.send(
                        "Page.navigate",
                        url=f"http://127.0.0.1:{server.server_port}/?story=calls",
                    )
                    page.wait("document.querySelector('.story-board') !== null")
                    page.evaluate("document.getElementById('story-next').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('2 / 5')"
                    )
                    assert (
                        page.evaluate(
                            "getComputedStyle(document.querySelector('.story-routes .now path'))"
                            ".strokeDasharray"
                        )
                        == "none"
                    )
                    text = page.evaluate("document.getElementById('details').innerText")
                    for fact in (
                        "original-call-one",
                        "original-call-two",
                        "relation:call:one",
                        "relation:call:two",
                        "observed",
                        "FACT",
                        "import-one",
                        "import-two",
                        "7",
                        "Candidates truncated: yes",
                        "complete()",
                        "Source file ID: source-file-one",
                        "Source file: ambiguous",
                    ):
                        assert fact in text
                    assert text.index("original-call-one") < text.index("original-call-two")
                    assert "2 candidates" in text
                    assert "Candidates truncated: no" in text
                    page.evaluate(
                        "document.querySelector('#details button[title=\"app.py:4\"]').click()"
                    )
                    page.wait("document.querySelector('.source .marked') !== null")
                    assert (
                        page.evaluate("document.querySelector('.source .marked').textContent")
                        == "   4  complete()"
                    )
                    page.evaluate(
                        "[...document.querySelectorAll('#details button')]"
                        ".find(button => button.textContent === 'Back to Story').click()"
                    )
                    page.wait("document.querySelector('.story-board') !== null")
                    page.evaluate("document.getElementById('story-next').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('3 / 5')"
                    )
                    partial = page.evaluate("document.getElementById('details').innerText")
                    assert page.evaluate(
                        "document.querySelector('.story-routes .now').classList.contains('unknown')"
                    )
                    assert "original-call-partial" in partial
                    assert "import-one" not in partial
                    assert "7 candidates" not in partial
                    assert "Binding import ID: none recorded" in partial
                    assert "Candidates truncated: no" in partial
                    assert "Source file: unavailable" in partial
                    assert "Source file: not observed" in partial
                    page.evaluate("document.getElementById('story-next').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('4 / 5')"
                    )
                    missing = page.evaluate("document.getElementById('details').innerText")
                    assert "No checked call relation is available" in missing
                    assert "original-call-one" not in missing
                    assert (
                        page.evaluate(
                            "getComputedStyle(document.querySelector('.story-routes .now path'))"
                            ".strokeDasharray"
                        )
                        != "none"
                    )
                    assert (
                        page.evaluate(
                            "document.querySelectorAll('.story-external-card.active svg').length"
                        )
                        == 3
                    )
                    assert page.evaluate(
                        "[...document.querySelectorAll('.story-external-routes path')]"
                        ".map(path => getComputedStyle(path).strokeDasharray !== 'none')"
                    ) == [True, True, True]
                    assert "Static call" not in missing
                    page.evaluate("document.getElementById('story-back').click()")
                    page.evaluate("document.getElementById('story-overview').click()")
                    page.wait("document.querySelectorAll('.story-routes path').length === 4")
                    assert "1 claim" in page.evaluate(
                        "document.querySelector('.story-status').innerText"
                    )
                    assert (
                        page.evaluate("document.querySelectorAll('.story-routes .claim').length")
                        == 1
                    )
                    assert (
                        page.evaluate(
                            "document.querySelectorAll('.story-external-routes .unknown').length"
                        )
                        == 1
                    )
                    assert "Direction unknown" in page.evaluate(
                        "document.querySelector('[data-system=queue]').innerText"
                    )
                    assert (
                        page.evaluate(
                            "getComputedStyle(document.querySelectorAll('.story-node')[3]).visibility"
                        )
                        == "visible"
                    )
            finally:
                server.shutdown()
                running.result(timeout=5)
