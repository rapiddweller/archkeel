# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Snapshot inspection never claims current verification."""

import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from http.client import HTTPConnection
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verdict import Scan, _rows, _synthetic

from archkeel import explorer_mcp
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity
from archkeel.explorer_verdict import Basis, Finding


@pytest.mark.parametrize("conditional", [False, True])
def test_stale_verdict_keeps_the_recorded_status_and_names_changed_inputs(
    tmp_path: Path, conditional: bool
) -> None:
    status = "CONDITIONAL_PASS" if conditional else "PASS"
    ids = ["approval-1"] if conditional else []
    presentation = {"status": status, "label": status, "premise_ids": ids}
    rule = {"rule": "R", **presentation}
    rows = replace(
        _rows(tmp_path),
        status=status,
        exit_code=0,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
        presentation=presentation,
        rules=(rule,),
    )
    scan = _synthetic(tmp_path, rows)
    assert scan.ask("verdict")["freshness"] == "fresh"
    (tmp_path / "scanned.txt").write_text("changed")

    answer = scan.ask("verdict")
    assert (answer["status"], answer["exit_code"], answer["premise_ids"]) == (status, 0, ids)
    assert answer["freshness"] == "stale"
    assert answer["changed_inputs"] == ["scanned.txt"]
    assert "run a new scan" in answer["action"]
    rules = scan.ask("rules")
    assert rules["verdict"] == presentation
    assert rules["items"] == [rule]
    assert rules["changed_inputs"] == ["scanned.txt"]
    assert "run a new scan" in rules["action"]
    registered: dict[str, object] = {}

    class Server:
        def tool(self, operation: object) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), scan.snapshot, tmp_path, scan.fingerprint)
    assert registered["verdict"]() == answer
    verified = registered["verify"]()
    assert verified["exit_code"] != 0
    assert verified["verdict"] == answer


@pytest.mark.usefixtures("studio_assets")
def test_changed_contract_identity_makes_the_verdict_stale(tmp_path: Path) -> None:
    rows = replace(
        _rows(tmp_path),
        status="PASS",
        exit_code=0,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
    )
    scan = _synthetic(tmp_path, rows)
    current = SnapshotIdentity("revision", "changed", "source")
    answer = query(scan.snapshot, tmp_path, "verdict", {}, current=current)
    assert (answer["status"], answer["exit_code"], answer["freshness"]) == ("PASS", 0, "stale")
    assert "run a new scan" in answer["action"]
    verification = query(scan.snapshot, tmp_path, "verify", {}, current=current)
    assert verification["exit_code"] != 0
    assert verification["verdict"] == answer
    assert answer["historical"] is True
    assert Scan(tmp_path, scan.snapshot).ask("verify")["exit_code"] != 0
    assert scan.ask("verify")["exit_code"] != 0
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/verify")
                fresh = json.loads(client.getresponse().read())
                assert fresh["exit_code"] != 0
                (tmp_path / "scanned.txt").write_text("changed")
                client.request("GET", "/api/verify")
                stale = json.loads(client.getresponse().read())
                assert stale["exit_code"] != 0
                assert stale["verdict"]["status"] == "PASS"
            finally:
                server.shutdown()
                running.result(timeout=3)


@pytest.mark.usefixtures("studio_assets")
def test_studio_rules_mark_a_changed_snapshot_as_history(tmp_path: Path) -> None:
    rows = replace(
        _rows(tmp_path),
        status="PASS",
        exit_code=0,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
        presentation={"status": "PASS", "label": "PASS", "premise_ids": []},
    )
    scan = _synthetic(tmp_path, rows)
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    # The input changes before the page asks: the snapshot is old for every query. A change
                    # after the navigation raced the first verdict query on a fast page.
                    (tmp_path / "scanned.txt").write_text("changed")
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#rule-verdicts summary') !== null")
                    page.evaluate("document.querySelector('#studio-more summary').click()")
                    page.wait("document.querySelector('#rule-verdicts summary').checkVisibility()")
                    page.evaluate("document.querySelector('#rule-verdicts summary').click()")
                    page.wait(
                        "document.getElementById('rule-summary').textContent.includes('stale')"
                    )
                    summary = page.evaluate("document.getElementById('rule-summary').textContent")
                    # The panel keeps the history mark and now says why the verdict is stale.
                    assert summary.startswith("Historical: PASS · stale")
                    assert "changed: scanned.txt" in summary, summary
                    assert "run a new scan" in summary, summary
                    visible = "document.getElementById('rule-summary').checkVisibility()"
                    assert page.evaluate(visible)
                    page.evaluate("document.getElementById('mode-explore').click()")
                    page.wait(READY)
                    assert not page.evaluate("document.getElementById('rule-verdicts').open")
                    assert not page.evaluate(visible)
            finally:
                server.shutdown()
                running.result(timeout=3)


def _violations_text(tmp_path: Path, at: str | None) -> str:
    finding = Finding("R1", "a.main", at, Basis.PROVEN, ())
    rule = {"rule": "R1", "status": "FAIL", "label": "FAIL", "premise_ids": []}
    presentation = {"status": "FAIL", "label": "FAIL", "premise_ids": []}
    rows = replace(
        _rows(tmp_path, findings=(finding,)),
        status="FAIL",
        exit_code=1,
        rules_violated=1,
        presentation=presentation,
        rules=(rule,),
    )
    scan = _synthetic(tmp_path, rows)
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#rule-verdicts summary') !== null")
                    page.evaluate("document.querySelector('#studio-more summary').click()")
                    page.wait("document.querySelector('#rule-verdicts summary').checkVisibility()")
                    page.evaluate("document.querySelector('#rule-verdicts summary').click()")
                    page.wait("document.querySelector('#rule-rows .rule-violations') !== null")
                    page.evaluate(
                        "document.querySelector('#rule-rows .rule-violations summary').click()"
                    )
                    page.wait("document.querySelector('#rule-rows .rule-violations li') !== null")
                    return str(page.evaluate("document.getElementById('rule-rows').innerText"))
            finally:
                server.shutdown()
                running.result(timeout=3)


def test_studio_rules_show_the_site_of_each_violation(tmp_path: Path) -> None:
    text = _violations_text(tmp_path, "src/a/main.py:3")
    assert "a.main · src/a/main.py:3" in text, text


def test_studio_rules_say_when_a_violation_has_no_published_site(tmp_path: Path) -> None:
    text = _violations_text(tmp_path, None)
    assert "a.main · site not published" in text, text
