# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Choosing a search result moves the map to it, and selects it when it has no scope of its own."""

import sqlite3
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import Browser, browser
from studio_dataset import READY, _new_studio_store

from archkeel.explorer.http.server import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")

CURRENT = "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
CRUMBS = "document.getElementById('scope-breadcrumbs').textContent"
HEADING = "document.querySelector('#selection-details h2')?.textContent"


def _search_and_choose(
    tmp_path: Path,
    native_schema: str,
    text: str,
    check: Callable[[Browser], None],
    row: str | None = None,
) -> None:
    for file in ("src/a/main.py", "src/b/main.py"):
        (tmp_path / file).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / file).write_text("def zeta():\n    pass\n")
    snapshot = tmp_path / "search.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:A", "Alpha"), ("component:B", "Bravo")],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,'module',?,?,'{}')",
            [
                ("module:a.main", "a.main", "component:A", "src/a/main.py"),
                ("module:b.main", "b.main", "component:B", "src/b/main.py"),
            ],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('definition:zeta','a.main.zeta','function','module:a.main',?)",
            ('{"module":"a.main","display_name":"zeta"}',),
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


def test_a_function_result_becomes_the_scope_and_is_selected(
    tmp_path: Path, native_schema: str
) -> None:
    def check(page: Browser) -> None:
        page.wait(f"{READY} && {CRUMBS} === 'System/Alpha/a.main/zeta'")
        page.wait(f"{HEADING} === 'zeta'")

    # The short name alone does not say which of several equal names a row is.
    _search_and_choose(tmp_path, native_schema, "zeta", check, "function · a.main.zeta")


def test_a_component_result_opens_that_component(tmp_path: Path, native_schema: str) -> None:
    def check(page: Browser) -> None:
        page.wait(f"{READY} && {CURRENT} === 'Bravo'")

    _search_and_choose(tmp_path, native_schema, "Bravo", check)
