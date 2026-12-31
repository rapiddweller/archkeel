# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer preserves the identity and complete detail of oversized findings."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode

import pytest
from studio_dataset import _new_studio_store

from archkeel.explorer.http.server import _ROUTES, StudioServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.verification.finding import (
    Basis,
    Finding,
    Unknown,
    VerdictRows,
    dict_list,
    finding_row_body,
    finding_sort_key,
    is_sha256_text,
    unknown_row_body,
)
from archkeel.explorer.verification.verdict import (
    read_findings,
    read_rules,
    read_unknowns,
)


def _seed_verdict(db: sqlite3.Connection, rows: VerdictRows) -> None:
    db.execute(
        "UPDATE snapshot_meta SET contract_digest=?",
        (rows.contract_digest,),
    )
    db.execute(
        "UPDATE verification_summary SET status=?,exit_code=?,rules_violated=?,unknown_rules=?,"
        "findings_count=?,gaps_count=?,count_fail=?,count_unknown=?,count_pass=?,"
        "count_conditional_pass=?,verdict_view_json=?",
        (
            rows.status,
            rows.exit_code,
            rows.rules_violated,
            rows.unknown_rules,
            len(rows.findings),
            len(rows.unknowns),
            rows.rules_violated,
            rows.unknown_rules,
            sum(rule.get("status") == "PASS" for rule in rows.rules),
            sum(rule.get("status") == "CONDITIONAL_PASS" for rule in rows.rules),
            None if rows.presentation is None else json.dumps(dict(rows.presentation)),
        ),
    )
    db.executemany("INSERT INTO source(path,digest) VALUES (?,?)", rows.sources.items())
    db.executemany("INSERT OR IGNORE INTO excluded(path) VALUES (?)", [(p,) for p in rows.excluded])
    db.executemany("INSERT INTO rationale(rule,text) VALUES (?,?)", rows.rationales.items())
    db.executemany(
        "INSERT INTO rule_verdict(id,kind,status,reason,body_json) VALUES (?,?,?,?,?)",
        [
            (
                row["rule"],
                row.get("kind") or "",
                row.get("status") or "UNKNOWN",
                row.get("reason"),
                json.dumps(dict(row)),
            )
            for row in rows.rules
        ],
    )
    db.executemany(
        "INSERT INTO gap(id,kind,rule,subject,reason,at,part,body_json) VALUES (?,?,?,?,?,?,?,?)",
        [
            (
                f"{i:08d}",
                gap.kind,
                gap.rule,
                gap.subject,
                gap.reason,
                gap.at,
                gap.part,
                json.dumps(unknown_row_body(gap)),
            )
            for i, gap in enumerate(
                sorted(
                    rows.unknowns, key=lambda gap: (gap.kind, gap.subject, gap.at or "", gap.reason)
                )
            )
        ],
    )
    findings = rows.findings
    if any(finding.canonical is None for finding in findings):
        findings = tuple(sorted(findings, key=finding_sort_key))
    for i, finding in enumerate(findings):
        body = finding_row_body(finding)
        db.execute(
            "INSERT INTO violation(id,rule,finding_id,kind,status,source_component,"
            "target_component,"
            "source,target,cause,observed_binding,contract_declaration,at,body_json) "
            "VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                f"{i:08d}",
                finding.rule,
                body.get("id"),
                body.get("kind"),
                body.get("status") or "FAIL",
                body.get("source_component"),
                body.get("target_component"),
                body.get("source"),
                body.get("target"),
                body.get("cause"),
                body.get("observed_binding"),
                body.get("contract_declaration"),
                finding.at,
                json.dumps(body),
            ),
        )
        for site in dict_list(body.get("locations")):
            path, line = site.get("path"), site.get("line")
            if isinstance(path, str) and type(line) is int and line >= 1:
                digest = rows.sources.get(path)
                if is_sha256_text(digest):
                    db.execute(
                        "INSERT OR IGNORE INTO source_file(path,digest) VALUES (?,?)",
                        (path, digest),
                    )
                    db.execute(
                        "INSERT OR IGNORE INTO location(ref_id,file_id,line) "
                        "SELECT ?,file_id,? FROM source_file WHERE path=?",
                        (location_reference(path, line), line, path),
                    )


def test_oversized_finding_does_not_block_the_list_and_detail_is_lossless(
    native_schema: str,
) -> None:
    db = sqlite3.connect(":memory:")
    _new_studio_store(db, native_schema, Path("."), verified=True)
    entries = [
        {
            "id": f"VIO-{i}",
            "rule": "R",
            "source": f"source-{i}",
            "cause": "cycle",
            "evidence": [f"evidence-{n}" for n in range(600)] if i == 1 else [],
            "locations": [{"path": f"src/{n}.py", "line": n + 1} for n in range(600)]
            if i == 1
            else [],
        }
        for i in range(3)
    ]
    rows = tuple(Finding("R", row["source"], None, Basis.PROVEN, (), None, row) for row in entries)
    _seed_verdict(db, VerdictRows("FAIL", 1, 1, 0, None, {}, rows, (), {}))
    cursor = ""
    seen = []
    while True:
        page = read_findings(db, Path("."), {"cursor": cursor, "limit": 1}, "snap", None)
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        assert page["total"] == 3
        seen.extend(page["items"])
        if not page["next_cursor"]:
            break
        cursor = page["next_cursor"]
    assert [row["id"] for row in seen] == ["VIO-0", "VIO-1", "VIO-2"]
    assert [row["finding_row"] for row in seen] == ["00000000", "00000001", "00000002"]
    assert seen[1]["detail_truncated"] is True
    assert "detail_row" not in seen[1]
    parts = []
    cursor = ""
    while True:
        page = read_findings(
            db,
            Path("."),
            {"detail_row": seen[1]["finding_row"], "detail_cursor": cursor},
            "snap",
            None,
        )
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        parts.append(page["text"])
        if not page["next_cursor"]:
            break
        cursor = page["next_cursor"]
    detail = json.loads("".join(parts))
    assert detail["id"] == "VIO-1"
    assert detail["evidence"] == entries[1]["evidence"]
    assert detail["locations"] == entries[1]["locations"]
    with pytest.raises(ValueError, match="stale or invalid"):
        read_findings(
            db, Path("."), {"detail_row": "00000000", "detail_cursor": cursor}, "snap", None
        )
    with pytest.raises(ValueError, match="unknown finding"):
        read_findings(db, Path("."), {"detail_row": "missing"}, "snap", None)


def test_long_summary_does_not_block_later_findings(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    _new_studio_store(db, native_schema, Path("."), verified=True)
    entries = [
        {"id": "VIO-1", "rule": "R", "source": "a", "cause": "x" * 100_000},
        {"id": "VIO-2", "rule": "R", "source": "b", "cause": "other"},
    ]
    rows = tuple(Finding("R", row["source"], None, Basis.PROVEN, (), None, row) for row in entries)
    _seed_verdict(db, VerdictRows("FAIL", 1, 1, 0, None, {}, rows, (), {}))
    first = read_findings(db, Path("."), {"limit": 1}, "snap", None)
    assert len(json.dumps(first).encode()) <= ANSWER_BYTES
    assert first["items"][0]["detail_truncated"] is True
    assert "cause" in first["items"][0]["summary_truncated_fields"]
    second = read_findings(db, Path("."), {"cursor": first["next_cursor"]}, "snap", None)
    assert second["items"][0]["id"] == "VIO-2"
    parts = []
    cursor = ""
    while True:
        page = read_findings(
            db, Path("."), {"detail_row": "00000000", "detail_cursor": cursor}, "snap", None
        )
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        parts.append(page["text"])
        cursor = page["next_cursor"]
        if cursor is None:
            break
    assert json.loads("".join(parts))["cause"] == entries[0]["cause"]


def test_shared_paginator_keeps_rule_and_gap_shapes(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    _new_studio_store(db, native_schema, Path("."), verified=True)
    rows = VerdictRows(
        "UNKNOWN",
        2,
        0,
        1,
        None,
        {},
        (),
        (Unknown("gap", "subject", "reason", None),),
        {},
        rules=({"rule": "R", "status": "UNKNOWN"},),
    )
    _seed_verdict(db, rows)
    assert read_rules(db, Path("."), {}, "snap", None)["items"] == [
        {"rule": "R", "status": "UNKNOWN"}
    ]
    gap = read_unknowns(db, Path("."), {}, "snap", None)["items"][0]
    assert gap["reason"]["text"] == "reason"
    assert "finding_row" not in gap


def test_read_unknowns_reports_native_gaps_count_separately(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    _new_studio_store(db, native_schema, Path("."), verified=True)
    rows = VerdictRows(
        "UNKNOWN",
        1,
        0,
        1,
        None,
        {},
        (),
        (
            Unknown("source_resolution_gap", "a.py", "unresolved import", None),
            Unknown("rule_unknown", "R", "undecided rule", "R"),
        ),
        {},
        rules=({"rule": "R", "status": "UNKNOWN"},),
    )
    _seed_verdict(db, rows)
    db.execute("UPDATE verification_summary SET gaps_count = 1")
    combined = read_unknowns(db, Path("."), {}, "snap", None)
    assert combined["total"] == 2
    assert combined["gaps_count"] == 1
    filtered = read_unknowns(db, Path("."), {"kind": "rule_unknown"}, "snap", None)
    assert filtered["total"] == 1
    assert filtered["gaps_count"] == 1


def test_read_unknowns_preserves_null_gaps_count() -> None:
    """Keep null native gaps_count as None without inventing 0 or copying total."""
    db = sqlite3.connect(":memory:")
    db.executescript(
        "CREATE TABLE snapshot_meta(complete INTEGER, artifact_kind TEXT, "
        "contract_revision TEXT, contract_digest TEXT, built_at_head TEXT, "
        "decision_key TEXT, evidence_key TEXT);"
        "INSERT INTO snapshot_meta VALUES (1, 'verification', 'rev', 'dig', 'h', 'd', 'e');"
        "CREATE TABLE verification_summary(status TEXT, exit_code INTEGER, "
        "rules_violated INTEGER, unknown_rules INTEGER, contract_digest TEXT, "
        "gaps_count INTEGER, premise TEXT);"
        "INSERT INTO verification_summary VALUES ('UNKNOWN', 3, 0, 1, 'dig', NULL, 'p');"
        "CREATE TABLE gap(id TEXT PRIMARY KEY, kind TEXT, rule TEXT, subject TEXT, "
        "reason TEXT, at TEXT, part TEXT, body_json TEXT);"
    )
    db.executemany(
        "INSERT INTO gap VALUES (?, ?, ?, ?, ?, NULL, NULL, ?)",
        [
            (
                "0",
                "source_resolution_gap",
                None,
                "a.py",
                "unresolved import",
                json.dumps({"kind": "source_resolution_gap", "reason": "unresolved import"}),
            ),
            (
                "1",
                "rule_unknown",
                "R",
                "R",
                "undecided rule",
                json.dumps({"kind": "rule_unknown", "rule": "R", "reason": "undecided rule"}),
            ),
        ],
    )
    missing = read_unknowns(db, Path("."), {}, "snap", None)
    assert missing["total"] == 2
    assert missing["gaps_count"] is None


def test_http_and_mcp_share_finding_detail(tmp_path: Path, native_schema: str) -> None:
    entry = {
        "id": "VIO-1",
        "rule": "R",
        "source": "a",
        "cause": "cycle",
        "locations": [{"path": f"src/{n}.py", "line": n + 1} for n in range(600)],
    }
    rows = VerdictRows(
        "FAIL", 1, 1, 0, None, {}, (Finding("R", "a", None, Basis.PROVEN, (), None, entry),), (), {}
    )
    snap = tmp_path / "snapshot.sqlite3"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _seed_verdict(db, rows)
    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), snap, tmp_path)
    assets = tmp_path / "assets"
    for file, _ in _ROUTES.values():
        path = assets / file
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("", encoding="utf-8")
    with (
        StudioServer(snap, tmp_path, 0, assets_dir=assets) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            client.request("GET", "/api/findings")
            response = client.getresponse()
            assert response.status == 200
            listing = json.loads(response.read())
            assert listing == registered["findings"]()
            assert listing["items"][0]["detail_truncated"] is True
            cursor = ""
            while True:
                args = {"detail_row": "00000000", **({"detail_cursor": cursor} if cursor else {})}
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/findings?" + urlencode(args))
                response = client.getresponse()
                assert response.status == 200
                http = json.loads(response.read())
                assert len(json.dumps(http).encode()) <= ANSWER_BYTES
                assert http == registered["findings"](**args)
                cursor = http["next_cursor"]
                if cursor is None:
                    break
        finally:
            server.shutdown()
            running.result(timeout=3)
