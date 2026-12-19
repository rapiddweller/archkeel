# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Studio's read-only design projection and contract export."""

import sqlite3
from pathlib import Path

import pytest
from studio_dataset import READY, _new_studio_store, as_target, open_studio, studio

from archkeel.explorer.http import server as core_explorer_http

ROOT = Path(__file__).resolve().parents[1]


def test_target_tree_keyboard_and_tabs_keep_the_newest_scope(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, native_schema: str
) -> None:
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,?)",
            [
                ("component:core", "core", "system", '{"public":[]}'),
                ("component:model", "model", "component:core", '{"public":["read"]}'),
                ("component:leaf", "leaf", "component:model", '{"public":[]}'),
            ],
        )
    monkeypatch.setattr(core_explorer_http, "query", as_target("12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const original = window.fetch;
              window.fetch = async (...args) => {
                const url = new URL(args[0], location.href);
                const response = await original(...args);
                if (url.pathname === '/api/v1/relations' &&
                    url.searchParams.get('element') === 'component:model' && window.holdModel) {
                  await new Promise(resolve => { window.releaseModel = resolve; });
                }
                return response;
              };
            }""",
        )
        open_studio(page, url)
        page.evaluate("document.getElementById('tree-toggle').click()")
        page.wait("document.getElementById('architecture-tree').checkVisibility()")
        views = "document.querySelectorAll('[aria-label=\"UML diagrams\"] button')"
        tree = "document.querySelectorAll('[role=treeitem]')"
        page.evaluate(f"{tree}[0].focus()")
        page.press("ArrowDown")
        page.press("ArrowDown")
        assert page.evaluate("document.activeElement.dataset.componentId") == "component:model"
        page.press(" ")
        assert page.evaluate(f"{tree}[2].ariaSelected") == "true"
        page.evaluate(f"{views}[3].click()")
        page.wait(f"{READY} && {views}[3].ariaPressed === 'true'")
        breadcrumb = "document.getElementById('scope-breadcrumbs').textContent"
        assert page.evaluate(breadcrumb) == "System/core/model/model interface"
        assert (
            page.evaluate("document.getElementById('studio-tab-inspector').ariaSelected") == "true"
        )
        page.evaluate("document.getElementById('studio-tab-contract').click()")
        assert (
            page.evaluate("document.getElementById('studio-tab-contract').ariaSelected") == "true"
        )

        page.evaluate(f"{views}[0].click()")
        page.wait(f"{READY} && {views}[0].ariaPressed === 'true'")
        page.evaluate(f"window.holdModel = true; {tree}[2].click()")
        page.wait(f"!{views}[3].disabled")
        page.evaluate(f"{views}[3].click()")
        page.wait("typeof window.releaseModel === 'function'")
        page.evaluate(f"{views}[0].click()")
        page.wait(f"{READY} && {views}[0].ariaPressed === 'true'")
        page.evaluate("window.releaseModel()")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate(breadcrumb) == "System"
        assert page.evaluate(f"{views}[0].ariaPressed") == "true"
        export = "document.querySelector('.studio-export')"
        page.wait(f"{export}.title === 'The artifact does not publish a complete contract tree.'")
        assert page.evaluate(f"{export}.disabled")
