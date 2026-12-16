# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published target holds remain distinct from the ruling and have snapshot-bound source."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from test_explorer_verdict import Scan, _rows, _synthetic
from test_explorer_verification import _verification_payload
from test_topology_target_holds import frame, hold

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.records.locations import location_reference


def _holds_snapshot(tmp_path: Path) -> Scan:
    scan = _synthetic(tmp_path, _rows(tmp_path))
    safe = hold("one", "one") | {"evidence": [{"id": "safe", "part": "one"}]}
    unindexed = hold("one", "one") | {"evidence": [{"id": "unindexed", "part": "one"}]}
    doc = frame([safe, hold("one", "one"), hold("two", "two"), unindexed])
    doc["locations"].update(
        {"safe": {"path": "a.py", "line": 4}, "unindexed": {"path": "a.py", "line": 1}}
    )
    doc["verification"] = _verification_payload(status="FAIL")
    text = "# header\n\n\nimport product\n"
    (tmp_path / "a.py").write_text(text)
    ref = location_reference("a.py", 4)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps(doc),))
        db.execute(
            "INSERT INTO location VALUES (?,?,?,?)",
            (ref, "a.py", 4, hashlib.sha256(text.encode()).hexdigest()),
        )
    return scan


def test_paged_target_holds_keep_occurrences_and_link_only_qualified_indexed_sites(tmp_path: Path):
    scan = _holds_snapshot(tmp_path)
    ref = location_reference("a.py", 4)
    first = scan.ask("verification", limit=1)
    assert first["verification"]["status"] == "FAIL"
    assert first["verification"]["counts"]["UNKNOWN"] == 0
    assert "target_holds" not in first["verification"]
    assert first["target_holds"]["total"] == 4 and first["target_holds"]["truncated"] is False
    found = list(first["target_holds"]["items"])
    cursor = first["next_cursor"]
    while cursor:
        page = scan.ask("verification", limit=1, cursor=cursor)
        assert page["snapshot"] == first["snapshot"]
        found.extend(page["target_holds"]["items"])
        cursor = page["next_cursor"]
    assert [(row["fact_id"], row["part"]) for row in found] == [
        ("I", "one"),
        ("I", "one"),
        ("I", "two"),
        ("I", "one"),
    ]
    assert [row["evidence"][0]["location"] for row in found] == [
        {"path": "a.py", "line": 4, "reference": ref},
        None,
        None,
        {"path": "a.py", "line": 1, "reference": None},
    ]
    source = scan.ask("source", reference=ref)
    assert (
        source["snapshot"] == first["snapshot"]
        and source["lines"][source["line"] - source["start"]] == "import product"
    )
    with sqlite3.connect(scan.snapshot) as db:
        doc = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        del doc["topology"]["target_holds"]
        db.execute("UPDATE frame SET document=?", (json.dumps(doc),))
    legacy = scan.ask("verification", limit=1)
    assert "target_holds" not in legacy and legacy["verification"] == first["verification"]


@pytest.mark.usefixtures("studio_assets")
def test_studio_shows_unknown_for_every_hold_and_opens_only_the_qualified_source(tmp_path: Path):
    scan = _holds_snapshot(tmp_path)
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#verification summary') !== null")
                    page.evaluate("document.querySelector('#studio-more summary').click()")
                    page.evaluate("document.querySelector('#verification summary').click()")
                    section = (
                        "document.querySelector('#verification section[aria-label=Gaps] details')"
                    )
                    page.wait(
                        f"{section}?.querySelector('summary')?.textContent.includes('4 of 4')"
                    )
                    page.evaluate(f"{section}.querySelector('summary').click()")
                    assert (
                        page.evaluate(f"{section}.innerText.match(/Target UNKNOWN/g).length") == 4
                    )
                    assert page.evaluate(f"{section}.querySelectorAll('button').length") == 1
                    page.evaluate(f"{section}.querySelector('button').click()")
                    page.wait(
                        f"{section}.querySelector('.marked')?.textContent"
                        ".includes('import product')"
                    )
            finally:
                server.shutdown()
                running.result(timeout=3)
