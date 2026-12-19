# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One Workspace selection is shown the same way in the Whiteboard and the Inspector."""

import threading
from pathlib import Path
from typing import Any

import pytest
from studio_dataset import flat_snapshot, layered_snapshot, open_scope, open_studio, studio

from archkeel.explorer.http import server as core_explorer_http

pytestmark = pytest.mark.usefixtures("studio_assets")

HEADING = "document.querySelector('#selection-details h2')?.textContent"
EDGE = "document.querySelector('.react-flow__edge')"
FOCUSED = "document.querySelectorAll('.react-flow__edge.ak-wb-edge-focused').length"
EMPTY = (
    "document.querySelector('#selection-details')"
    "?.innerText.includes('Select an item or relation.')"
)


def _card(name: str) -> str:
    return f"document.querySelector('[data-id=\"component:{name}\"] .ak-wb-card-button')"


def test_a_selected_edge_is_one_selection_in_board_and_inspector(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.facet("declared")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
        assert page.evaluate(FOCUSED) == 0
        assert page.evaluate(f"{EMPTY}")
        edge_id = page.evaluate(f"{EDGE}.getAttribute('data-id')")
        page.evaluate(f"{EDGE}.dispatchEvent(new MouseEvent('click', {{bubbles: true}}))")
        page.inspect_line()
        # The Whiteboard marks the Workspace edge; the Inspector shows the same relation.
        page.wait(f"{FOCUSED} === 1")
        assert (
            page.evaluate(
                "document.querySelector('.react-flow__edge.ak-wb-edge-focused').getAttribute('data-id')"
            )
            == edge_id
        )
        page.wait(f"{HEADING}?.includes('→')")
        kind = page.evaluate("document.querySelector('#selection-details strong')?.textContent")
        assert kind == "requires"
        # Selecting an item replaces the Inspector content and clears the line.
        page.select_map_card(_card("edge-0"))
        page.wait(f"{HEADING} === 'edge-0'")
        assert not page.evaluate(f"{HEADING}.includes('→')")
        # Selecting the line again and clearing the pane clears both.
        page.evaluate(f"{EDGE}.dispatchEvent(new MouseEvent('click', {{bubbles: true}}))")
        page.inspect_line()
        page.wait(f"{HEADING}?.includes('→')")
        page.evaluate("document.querySelector('.react-flow__pane').click()")
        page.wait(f"{EMPTY}")
        assert page.evaluate(FOCUSED) == 0


def test_selecting_another_item_replaces_the_inspector_content(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait(f"{_card('flat-0')} !== null")
        page.select_map_card(_card("flat-0"))
        page.wait(f"{HEADING} === 'flat-0'")
        page.select_map_card(_card("flat-1"))
        page.wait(f"{HEADING} === 'flat-1'")
        details = "document.querySelector('#selection-details').innerText"
        assert not page.evaluate(f"{details}.includes('flat-0')")


def test_a_scope_change_clears_the_selection(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2, part=True)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelector('[data-id=\"part:main\"]') !== null")
        part = "document.querySelector('[data-id=\"part:main\"] .ak-wb-card-button')"
        page.select_map_card(part)
        page.wait(f"{HEADING} === 'main'")
        open_scope(page, "part:main", "main")
        page.wait(f"{EMPTY}")
        assert page.evaluate(f"{HEADING}") is None


def test_a_stale_evidence_reply_is_dropped_when_the_selection_changes(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2, part=False)
    real = core_explorer_http.query
    entered = threading.Event()
    release = threading.Event()
    holding = {"on": True}

    def query(path: Path, root: Path, operation: str, args: dict[str, Any], **options: Any) -> Any:
        result = real(path, root, operation, args, **options)
        if operation == "evidence" and holding["on"]:
            entered.set()
            assert release.wait(20)
            result["items"] = [{"path": "STALE.py", "line": 1, "reference": "stale"}]
            result["total"] = result["evidence_total"] = 1
            result["evidence_truncated"] = False
        return result

    monkeypatch.setattr(core_explorer_http, "query", query)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.facet("declared")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
        page.evaluate(f"{EDGE}.dispatchEvent(new MouseEvent('click', {{bubbles: true}}))")
        page.inspect_line()
        page.wait(f"{HEADING}?.includes('→')")
        page.evaluate(
            "[...document.querySelectorAll('#selection-details summary')]"
            ".find(s => s.textContent === 'Evidence sites').click()"
        )
        assert entered.wait(10)
        # The selection moves on while the reply is pending.
        page.select_map_card(_card("edge-0"))
        page.wait(f"{HEADING} === 'edge-0'")
        release.set()
        page.evaluate("new Promise(resolve => setTimeout(resolve, 500))")
        shown = page.evaluate("document.getElementById('selection-details').innerText")
        assert "STALE.py" not in shown
        assert page.evaluate(f"{HEADING}") == "edge-0"
        # Control: the same reply is shown when the selection stays.
        holding["on"] = True
        entered.clear()
        release.clear()
        page.evaluate(f"{EDGE}.dispatchEvent(new MouseEvent('click', {{bubbles: true}}))")
        page.inspect_line()
        page.wait(f"{HEADING}?.includes('→')")
        page.evaluate(
            "[...document.querySelectorAll('#selection-details summary')]"
            ".find(s => s.textContent === 'Evidence sites').click()"
        )
        assert entered.wait(10)
        release.set()
        page.wait("document.getElementById('selection-details').innerText.includes('STALE.py')")
