# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Snapshot inspection never claims current verification."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from http.client import HTTPConnection
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_review_query import node
from test_explorer_verdict import Scan, _rows, _synthetic

from archkeel.exchange.core_contract import read_tree
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import Basis, Finding


@pytest.mark.parametrize("conditional", [False, True])
def test_stale_verdict_keeps_the_recorded_status_and_names_changed_inputs(
    tmp_path: Path, conditional: bool, native_schema: str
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
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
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
    assert verified["verdict"] | {"store_layers": verified["store_layers"]} == answer

    stamped: dict[str, object] = {}

    class StampedServer:
        def tool(self, operation: object) -> None:
            stamped[operation.__name__] = operation

    explorer_mcp._verdict_tools(
        StampedServer(),
        scan.snapshot,
        tmp_path,
        lambda: (scan.fingerprint(), "2026-12-18T00:00:00Z"),
    )
    mcp_verdict = stamped["verdict"]()
    assert mcp_verdict.get("freshness_checked_at") == "2026-12-18T00:00:00Z"
    assert {k: v for k, v in mcp_verdict.items() if k != "freshness_checked_at"} == answer
    assert stamped["verify"]().get("freshness_checked_at") == "2026-12-18T00:00:00Z"


@pytest.mark.usefixtures("studio_assets")
def test_changed_contract_identity_makes_the_verdict_stale(
    tmp_path: Path, native_schema: str
) -> None:
    rows = replace(
        _rows(tmp_path),
        status="PASS",
        exit_code=0,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
    )
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
    current = SnapshotIdentity("revision", "changed", "source")
    answer = query(scan.snapshot, tmp_path, "verdict", {}, current=current)
    assert (answer["status"], answer["exit_code"], answer["freshness"]) == ("PASS", 0, "stale")
    assert "run a new scan" in answer["action"]
    verification = query(scan.snapshot, tmp_path, "verify", {}, current=current)
    assert verification["exit_code"] != 0
    assert verification["verdict"] | {"store_layers": verification["store_layers"]} == answer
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


def _with_verification_rows(scan: Scan, verification: dict[str, object]) -> None:
    """Replace the published result fields used by the verification readers."""
    revision = verification["revision"]
    counts = verification["counts"]
    findings = verification["findings"]
    assert isinstance(revision, dict) and isinstance(counts, dict) and isinstance(findings, list)
    published = {
        key: verification[key]
        for key in (
            "access_causes",
            "gaps",
            "premises",
            "rules",
            "scope_holds",
            "undecided_accesses",
            "undecided_evidence_ids",
        )
        if key in verification
    }
    with sqlite3.connect(scan.snapshot) as db:
        db.execute(
            "UPDATE snapshot_meta SET contract_revision=?, built_dirty=?",
            (revision["contract_revision"], revision["dirty"]),
        )
        db.execute(
            "UPDATE verification_summary SET status=?,scope=?,findings_count=?,gaps_count=?,"
            "count_pass=?,count_fail=?,count_unknown=?,count_conditional_pass=?,"
            "declared_rules_count=?,builtin_checks_count=?,evaluated_rules_count=?,"
            "verdict_view_json=json_set(coalesce(verdict_view_json,'{}'),'$.published',json(?))",
            (
                verification["status"],
                verification["scope"],
                verification["findings_count"],
                verification["gaps_count"],
                counts["PASS"],
                counts["FAIL"],
                counts["UNKNOWN"],
                counts["CONDITIONAL_PASS"],
                verification.get("declared_rules_count"),
                verification.get("builtin_checks_count"),
                verification.get("evaluated_rules_count"),
                json.dumps(published),
            ),
        )
        db.execute("INSERT OR REPLACE INTO rationale(rule,text) VALUES ('R1','Keep clean.')")
        db.execute("DELETE FROM violation")
        db.executemany(
            "INSERT INTO violation(id,rule,finding_id,status,body_json) VALUES (?,?,?,?,?)",
            [
                (f"{i:08d}", row["rule"], row["id"], row["status"], json.dumps(row))
                for i, row in enumerate(findings)
            ],
        )


def _verification_payload(
    *,
    status: str = "PASS",
    findings: list[dict[str, object]] | None = None,
    rules: list[dict[str, object]] | None = None,
) -> dict[str, object]:
    items = findings or []
    return {
        "kind": "current",
        "mode": "verification",
        "status": status,
        "scope": "complete",
        "revision": {"git_head": "a" * 40, "dirty": False, "contract_revision": "b" * 64},
        "counts": {
            "PASS": 1 if status == "PASS" else 0,
            "CONDITIONAL_PASS": 0,
            "UNKNOWN": 0,
            "FAIL": 1 if status == "FAIL" else 0,
        },
        "findings_count": len(items),
        "gaps_count": 0,
        "findings": items,
        "gaps": [],
        "unknown": [],
        "premises": [],
        "rules": rules
        or [{"id": "R1", "kind": "forbidden_dependency", "status": status, "rationale": None}],
    }


@pytest.mark.usefixtures("studio_assets")
def test_studio_verification_panel_marks_a_changed_snapshot_as_history(
    tmp_path: Path, native_schema: str
) -> None:
    rows = replace(
        _rows(tmp_path),
        status="PASS",
        exit_code=0,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
        presentation={"status": "PASS", "label": "PASS", "premise_ids": []},
    )
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
    _with_verification_rows(scan, _verification_payload(status="PASS"))
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    # The input changes before the page asks: the snapshot is historical and stale.
                    (tmp_path / "scanned.txt").write_text("changed")
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#verification summary') !== null")
                    # Redundant RulesPanel is retired; VerificationPanel is the single authority.
                    assert page.evaluate("document.getElementById('rule-verdicts')") is None
                    page.evaluate("document.querySelector('#studio-more summary').click()")
                    page.wait("document.querySelector('#verification summary').checkVisibility()")
                    page.evaluate("document.querySelector('#verification summary').click()")
                    page.wait(
                        "document.getElementById('verification-kind')"
                        "?.dataset.kind === 'historical'"
                    )
                    summary = page.evaluate(
                        "document.getElementById('verification-kind').textContent"
                    )
                    assert "Historical snapshot" in summary
                    assert "stale" in summary
                    assert "changed: scanned.txt" in summary, summary
                    assert "run a new scan" in summary, summary
                    visible = "document.getElementById('verification-kind').checkVisibility()"
                    assert page.evaluate(visible)
                    page.evaluate("document.getElementById('mode-explore').click()")
                    page.wait(READY)
                    assert not page.evaluate("document.getElementById('studio-more').open")
                    assert not page.evaluate(visible)
            finally:
                server.shutdown()
                running.result(timeout=3)


def _violations_text(tmp_path: Path, locations: list[dict[str, object]], native_schema: str) -> str:
    finding = Finding("R1", "a.main", "src/a/main.py:3" if locations else None, Basis.PROVEN, ())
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
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
    _with_verification_rows(
        scan,
        _verification_payload(
            status="FAIL",
            findings=[
                {
                    "id": "F1",
                    "rule": "R1",
                    "status": "FAIL",
                    "source_component": "a",
                    "target_component": "b",
                    "source": "a.main",
                    "target": "b.store",
                    "cause": "forbidden import",
                    "evidence": ["E1"],
                    "locations": locations,
                    "guidance": None,
                    "from_declared_reach": False,
                }
            ],
        ),
    )
    with _ExplorerServer(scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#verification summary') !== null")
                    page.evaluate("document.querySelector('#studio-more summary').click()")
                    page.wait("document.querySelector('#verification summary').checkVisibility()")
                    page.evaluate("document.querySelector('#verification summary').click()")
                    page.wait("document.querySelector('#verification-findings li') !== null")
                    return str(
                        page.evaluate("document.getElementById('verification-findings').innerText")
                    )
            finally:
                server.shutdown()
                running.result(timeout=3)


def test_studio_verification_shows_the_site_of_each_violation(
    tmp_path: Path, native_schema: str
) -> None:
    text = _violations_text(
        tmp_path, [{"path": "src/a/main.py", "line": 3, "column": 1, "end_line": 3}], native_schema
    )
    assert "a.main" in text and "src/a/main.py:3" in text, text


def test_studio_verification_says_when_a_violation_has_no_published_site(
    tmp_path: Path, native_schema: str
) -> None:
    text = _violations_text(tmp_path, [], native_schema)
    assert "a.main" in text and "site not published" in text, text


@pytest.mark.usefixtures("studio_assets")
def test_prominent_summary_bar_shows_authoritative_counts_filters_panel_and_persists_in_design(
    tmp_path: Path,
    release_core: Path,
    native_schema: str,
) -> None:
    """Summary bar is visible without opening More across Explore and Design, shows Core counts
    (not paginated row lengths), filters #verification on click, and marks stale runs historical."""
    (tmp_path / ".archkeel.json").write_text(json.dumps(node("app")), encoding="utf-8")
    revision = read_tree(tmp_path, release_core)["architecture_revision"]
    assert isinstance(revision, str)
    payload = _verification_payload(
        status="FAIL",
        findings=[
            {
                "id": "F1",
                "rule": "DECL-FAIL",
                "status": "FAIL",
                "source_component": "a",
                "target_component": "b",
                "source": "a.main",
                "target": "b.store",
                "cause": "forbidden import",
                "evidence": ["E1"],
                "locations": [],
                "guidance": None,
                "from_declared_reach": False,
            }
        ],
        rules=[
            {
                "id": "DECL-FAIL",
                "kind": "complete_requires",
                "origin": "declared",
                "status": "FAIL",
                "rationale": "Declared imports only.",
            },
            {
                "id": "WINDOWS-ACCEPTED",
                "kind": "windows_accepted",
                "origin": "built_in",
                "status": "CONDITIONAL_PASS",
                "rationale": None,
            },
        ],
    ) | {
        "revision": {"git_head": "a" * 40, "dirty": False, "contract_revision": revision},
        "counts": {"PASS": 2, "CONDITIONAL_PASS": 1, "FAIL": 2, "UNKNOWN": 1},
        "declared_rules_count": 5,
        "builtin_checks_count": 2,
        "evaluated_rules_count": 6,
        "findings_count": 3,
        "gaps_count": 2,
    }
    rows = replace(
        _rows(tmp_path),
        status="FAIL",
        exit_code=1,
        sources={"scanned.txt": hashlib.sha256(b"scanned").hexdigest()},
        presentation={"status": "FAIL", "label": "FAIL", "premise_ids": []},
    )
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
    _with_verification_rows(scan, payload)
    with _ExplorerServer(
        scan.snapshot, tmp_path, 0, fingerprint=scan.fingerprint, core=lambda: release_core
    ) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "chrome", width=1440, height=900) as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.getElementById('verification-summary')?.checkVisibility()")
                    # 1. Visible WITHOUT opening More.
                    assert not page.evaluate("document.getElementById('studio-more').open")
                    summary_text = page.evaluate(
                        "document.getElementById('verification-summary').innerText"
                    )
                    assert "Gaps 2" in summary_text and "Undecided accesses" in summary_text
                    page.evaluate("document.querySelector('.studio-measurements summary').click()")
                    summary_text = page.evaluate(
                        "document.getElementById('verification-summary').innerText"
                    )
                    # 2. Authoritative counts (not derived from the 2 rule rows).
                    for expected in (
                        "FAIL",
                        "Declared 5",
                        "Built-in 2",
                        "Evaluated 6",
                        "PASS 2",
                        "CONDITIONAL PASS 1",
                        "FAIL 2",
                        "UNKNOWN 1",
                        "Violations 3",
                        "Gaps 2",
                        revision[:8],
                        "Current · fresh (matches tree)",
                    ):
                        assert expected in summary_text, (expected, summary_text)
                    assert (
                        page.evaluate(
                            "document.querySelector('#verification-summary [data-snapshot-kind]')"
                            ".dataset.snapshotKind"
                        )
                        == "current"
                    )
                    assert (
                        page.evaluate(
                            "document.querySelector("
                            "'#verification-summary [data-evaluated-revision]')"
                            ".dataset.evaluatedRevision"
                        )
                        == revision
                    )

                    # 3. Clicking each verdict counter opens #verification pre-filtered.
                    for word in ("PASS", "CONDITIONAL_PASS", "FAIL", "UNKNOWN"):
                        btn = f'#verification-summary .studio-verif-count[data-verdict="{word}"]'
                        page.evaluate(f"document.querySelector({btn!r}).click()")
                        page.wait(
                            f"document.getElementById('verification').open && "
                            f"document.getElementById('verification-verdict').value === '{word}'"
                        )
                        assert not page.evaluate("document.getElementById('studio-more').open")
                        assert (
                            page.evaluate(f"document.querySelector({btn!r}).ariaPressed") == "true"
                        )
                    # Clicking Evaluated opens unfiltered and shows rule origin badges.
                    page.evaluate(
                        "document.querySelector("
                        "'#verification-summary button[data-verif-action=\"evaluated\"]')"
                        ".click()"
                    )
                    page.wait("document.getElementById('verification-verdict').value === ''")
                    origins = page.evaluate(
                        "[...document.querySelectorAll('#verification-rules .verification-origin')]"
                        ".map(el => el.dataset.origin + ':' + el.textContent)"
                    )
                    assert origins == ["declared:declared", "built_in:built-in"], origins

                    # 4. Stays visible in Design mode WITHOUT opening More.
                    page.evaluate("document.getElementById('mode-design').click()")
                    page.wait("document.getElementById('mode-design').ariaPressed === 'true'")
                    assert not page.evaluate("document.getElementById('studio-more').open")
                    assert page.evaluate(
                        "document.getElementById('verification-summary').checkVisibility()"
                    )

                    # 5. Stale input marks the summary bar as historical (never current).
                    (tmp_path / "scanned.txt").write_text("changed after scan")
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.getElementById('verification-summary')?.checkVisibility()")
                    freshness_el = (
                        "document.querySelector('#verification-summary [data-snapshot-kind]')"
                    )
                    page.wait(f"{freshness_el}?.dataset.snapshotKind === 'historical'")
                    freshness_text = page.evaluate(f"{freshness_el}.textContent")
                    assert "Historical" in freshness_text and "stale" in freshness_text
                    assert "Current" not in freshness_text
            finally:
                server.shutdown()
                running.result(timeout=3)
