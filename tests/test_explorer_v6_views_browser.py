# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Interface view draws a marker-6 contract: signatures, errors, fields and enum members."""

from __future__ import annotations

import json
from pathlib import Path

from explorer_support import Browser
from studio_dataset import READY, marker_6_documents, open_studio, publish_target_tree, studio


def _select(page: Browser, component: str) -> None:
    page.wait(f"document.querySelector('[data-component-id={json.dumps(component)}]') !== null")
    page.evaluate(f"document.querySelector('[data-component-id={json.dumps(component)}]').click()")


def test_the_interface_view_draws_a_marker_6_interface(tmp_path: Path, core_binary: Path) -> None:
    snapshot = publish_target_tree(tmp_path, marker_6_documents(), core_binary)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        _select(page, "component:api")
        page.evaluate(
            "[...document.querySelectorAll('[aria-label=\"UML diagrams\"] button')]"
            ".find(b => b.textContent === 'Interface').click()"
        )
        page.wait(
            f"document.querySelector('.ak-uml-stage .ak-uml-classifier') !== null && {READY}", 60
        )
        board = page.evaluate("document.querySelector('.ak-uml-stage').innerText")
        assert (
        assert "+ fetch(cursor: optional<text>, level: Level, limit?: int)" in board, board
        assert "bool throws Failure «async»" in board, board
        ), board
        assert "message: text" in board, board
        assert "Low" in board and "High(by: int)" in board, board
        # The consumer is the root, which requires `calls.fetch`: its responsibility text is drawn.
        assert "Use the api." in board, board
        origin = page.evaluate("document.querySelector('.ak-uml-origin').dataset.origin")
        assert origin == "declared"
        # No Eval result per interface exists, so no card reads verified.
        assert page.evaluate("document.querySelector('[data-origin=verified]') === null")
        labels = page.evaluate(
            "[...document.querySelectorAll('.ak-uml-verification')].map(node => node.textContent)"
        )
        assert labels and set(labels) == {"not verified"}, labels
        # A complete set carries no state note.
        assert page.evaluate("document.querySelector('[data-interface-state]') === null")
