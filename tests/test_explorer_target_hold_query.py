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
from explorer_support import BrowserError, browser
from test_explorer_verdict import Scan, _rows, _synthetic
from test_explorer_verification import _verification_payload, _with_verification_rows
from test_topology_target_holds import frame, hold

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.verification.projection import read_target_holds


def _holds_snapshot(tmp_path: Path, native_schema: str) -> Scan:
    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    safe = hold("one", "one") | {"evidence": [{"id": "safe", "part": "one"}]}
    unindexed = hold("one", "one") | {"evidence": [{"id": "unindexed", "part": "one"}]}
    _with_verification_rows(scan, _verification_payload(status="FAIL"))
    text = "# header\n\n\nimport product\n"
    (tmp_path / "a.py").write_text(text)
    ref = location_reference("a.py", 4)
    places = {"safe": {"path": "a.py", "line": 4}, "unindexed": {"path": "a.py", "line": 1}}
    items = [safe, hold("one", "one"), hold("two", "two"), unindexed]
    topology = frame(items)["topology"]
    assert isinstance(topology, dict)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute(
            "UPDATE verification_summary SET complete=0,truncated=1,total=NULL,"
            "verdict_view_json=json_set(verdict_view_json,'$.topology_total',json(?),"
            "'$.target_holds',json(?))",
            (json.dumps(topology["total"]), json.dumps({"total": len(items), "truncated": False})),
        )
        db.executemany(
            "INSERT INTO topology_target_hold(seq,fact_id,source,part,evidence_total,"
            "evidence_truncated,evidence_json) VALUES (?,?,?,?,?,?,?)",
            [
                (
                    i,
                    item["fact_id"],
                    item["source"],
                    item["part"],
                    item["evidence_total"],
                    item["evidence_truncated"],
                    json.dumps(
                        [
                            evidence | {"location": places.get(evidence["id"])}
                            for evidence in item["evidence"]
                        ]
                    ),
                )
                for i, item in enumerate(items)
            ],
        )
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,'a.py',?)",
            (hashlib.sha256(text.encode()).hexdigest(),),
        )
        db.execute("INSERT INTO location(ref_id,file_id,line) VALUES (?,1,4)", (ref,))
    return scan


def test_hold_reader_bounds_the_rows_it_decodes(tmp_path: Path, native_schema: str) -> None:
    scan = _holds_snapshot(tmp_path, native_schema)
    with sqlite3.connect(scan.snapshot) as db:
        page = read_target_holds(db, range(1, 3))
    assert page is not None
    assert [item.part for item in page.items] == ["one", "two"]
    assert page.total == 4 and not page.truncated


def test_paged_target_holds_keep_occurrences_and_link_only_qualified_indexed_sites(
    tmp_path: Path, native_schema: str
):
    scan = _holds_snapshot(tmp_path, native_schema=native_schema)
    ref = location_reference("a.py", 4)
    first = scan.ask("verification", limit=1)
    assert first["verification"]["status"] == "FAIL"
    assert first["verification"]["counts"]["UNKNOWN"] == 0
    assert "target_holds" not in first["verification"]
    assert "target_holds" not in scan.ask("verdict")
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
        db.execute("DELETE FROM topology_target_hold")
        db.execute(
            "UPDATE verification_summary SET "
            "verdict_view_json=json_remove(verdict_view_json,'$.target_holds')"
        )
    legacy = scan.ask("verification", limit=1)
    assert "target_holds" not in legacy and legacy["verification"] == first["verification"]


@pytest.mark.parametrize("delivered", [0, 1])
def test_target_hold_limits_are_independent_of_topology_limits(
    tmp_path: Path, native_schema: str, delivered: int
) -> None:
    scan = _holds_snapshot(tmp_path, native_schema)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("DELETE FROM topology_target_hold WHERE seq >= ?", (delivered,))
        db.execute(
            "UPDATE verification_summary SET truncated=0,"
            "verdict_view_json=json_set(verdict_view_json,'$.target_holds',json(?))",
            (json.dumps({"total": 7, "truncated": True}),),
        )
    page = scan.ask("verification")["target_holds"]
    assert page["total"] == 7 and page["truncated"] is True
    assert len(page["items"]) == delivered


@pytest.mark.usefixtures("studio_assets")
def test_studio_shows_unknown_for_every_hold_and_opens_only_the_qualified_source(
    tmp_path: Path, native_schema: str
):
    scan = _holds_snapshot(tmp_path, native_schema=native_schema)
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#verification summary') !== null")
                    page.evaluate("document.getElementById('studio-more').open = true")
                    page.evaluate("document.getElementById('verification').open = true")
                    section = (
                        "document.querySelector('#verification section[aria-label=Gaps] details')"
                    )
                    try:
                        page.wait(
                            f"{section}?.querySelector('summary')?.textContent.includes('4 of 4')",
                            timeout=10,
                        )
                    except BrowserError as error:
                        panel = page.evaluate("document.body.innerText")
                        raise AssertionError(panel) from error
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
