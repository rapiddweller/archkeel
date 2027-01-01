# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An outgoing call row shows what was called and where, also when the target is unresolved."""

import hashlib
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY, _new_studio_store

from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.records.locations import location_reference

pytestmark = pytest.mark.usefixtures("studio_assets")


def _calls_text(tmp_path: Path, native_schema: str, located: bool) -> str:
    file = "src/a/main.py"
    source = "def f():\n    action = f\n    dynamic()\n    action()\n"
    (tmp_path / file).parent.mkdir(parents=True)
    (tmp_path / file).write_text(source)
    snapshot = tmp_path / "calls.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:A','A','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES ('module:a.main','a.main','module','component:A',?,'{}')",
            (file,),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('definition:function','a.main.f','function','module:a.main',?)",
            ('{"module":"a.main","display_name":"f"}',),
        )
        db.execute(
            "INSERT INTO relation"
            "(id,source,kind,resolution,fact_id,source_name,evidence_count,body) "
            "VALUES ('call:unknown-call','definition:function','call','unresolved',"
            "'unknown-call','a.main.f',?,?)",
            (
                int(located),
                '{"expression":"dynamic()","candidates":[],"candidates_truncated":false}',
            ),
        )
        db.execute(
            "INSERT INTO relation"
            "(id,source,target,kind,resolution,fact_id,source_name,target_name,body) "
            "VALUES ('call:maybe','definition:function','definition:function','call',"
            "'partially_resolved','maybe','a.main.f','a.main.f',?)",
            ('{"expression":"action()"}',),
        )
        if located:
            db.execute(
                "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
                (file, hashlib.sha256(source.encode()).hexdigest()),
            )
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,3)",
                (location_reference(file, 3),),
            )
            db.execute(
                "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
                "VALUES ('call:unknown-call',0,1,'E1')"
            )
    with StudioServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                page.wait((card % "component:A") + " !== null")
                page.evaluate((card % "component:A") + ".focus()")
                page.press("Enter")
                module = "document.querySelector('[data-id=\"module:a.main\"] .ak-wb-card-button')"
                page.wait(module + " !== null")
                page.evaluate(module + ".focus()")
                page.press("Enter")
                function = "document.querySelector('.ak-wb-card [aria-label$=\"function\"]')"
                page.wait(function + " !== null")
                page.evaluate(function + ".click()")
                page.wait("document.querySelector('#selection-details h2')?.textContent === 'f'")
                for pattern in ("Observed calls", "Outgoing Call", "unresolved target"):
                    page.evaluate(
                        "[...document.querySelectorAll('#selection-details summary')]"
                        f".filter(s => s.textContent.includes({pattern!r})).forEach(s => s.click())"
                    )
                    page.wait("new Promise(resolve => setTimeout(() => resolve(true), 1200))")
                text = str(page.evaluate("document.querySelector('#selection-details').innerText"))
                page.evaluate("document.querySelector('.open-call-map').click()")
                target = "document.querySelector('.call-out button[data-proof=partial]')"
                page.wait(f"{target} !== null", 10)
                page.evaluate(f"{target}.click()")
                details = "document.querySelector('.call-detail')"
                page.wait(f"{details} !== null", 10)
                label = page.evaluate(f"{details}.innerText")
                assert "Open possible target" in label and "Open resolved target" not in label, (
                    label
                )
                return text
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_an_unresolved_call_row_shows_the_expression_and_the_site(
    tmp_path: Path, native_schema: str
) -> None:
    text = _calls_text(tmp_path, native_schema, located=True)
    assert "Known resolved targets (0)" in text, text
    assert "dynamic()" in text, text
    assert "src/a/main.py:3" in text, text


def test_a_call_row_without_a_site_says_so(tmp_path: Path, native_schema: str) -> None:
    text = _calls_text(tmp_path, native_schema, located=False)
    assert "dynamic()" in text and "This relation has no indexed source location." in text, text
