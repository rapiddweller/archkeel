# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A type page names its fields when the scan publishes them, and says so when it does not."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY, _new_studio_store

from archkeel.explorer.http.server import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")


def _type_page(tmp_path: Path, native_schema: str, name: str, **shape: object) -> str:
    (tmp_path / "src").mkdir(parents=True)
    (tmp_path / "src/api.py").write_text("pass\n")
    snapshot = tmp_path / "types.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:core','Core','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES ('module:pkg.api','pkg.api','module','component:core','src/api.py','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,language,body) "
            "VALUES (?,?,'class','module:pkg.api','rust',?)",
            (
                f"definition:{name}",
                f"pkg.api.{name}",
                json.dumps(
                    {
                        "display_name": name,
                        "module": "pkg.api",
                        **shape,
                    }
                ),
            ),
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                page.wait((card % "component:core") + " !== null")
                page.evaluate((card % "component:core") + ".focus()")
                page.press("Enter")
                module = "document.querySelector('[data-id=\"module:pkg.api\"] .ak-wb-card-button')"
                page.wait(module + " !== null")
                page.evaluate(module + ".focus()")
                page.press("Enter")
                target = card % f"definition:{name}"
                page.wait(target + " !== null")
                page.evaluate(target + ".click()")
                heading = "document.querySelector('#selection-details h2')?.textContent"
                page.wait(f"{heading} === {name!r}")
                return str(page.evaluate("document.querySelector('#selection-details').innerText"))
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_a_type_without_published_fields_says_so(tmp_path: Path, native_schema: str) -> None:
    text = _type_page(tmp_path, native_schema, "Plain")
    assert "Fields: not published" in text, text


def test_a_type_with_published_fields_names_them(tmp_path: Path, native_schema: str) -> None:
    text = _type_page(
        tmp_path, native_schema, "Shaped", property_names=["alpha", "beta"], members_complete=True
    )
    assert "Fields: alpha, beta" in text and "Fields: not published" not in text, text
    text = _type_page(
        tmp_path / "second",
        native_schema,
        "Partial",
        property_names=["alpha"],
        members_complete=False,
    )
    assert "Fields: alpha" in text and "the list is incomplete" in text, text
