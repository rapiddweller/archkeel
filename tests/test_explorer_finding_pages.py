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

from archkeel.explorer.http.server import _ROUTES, _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.finding import Basis, Finding, Unknown, VerdictRows
from archkeel.explorer.verification.verdict import (
    read_findings,
    read_rules,
    read_unknowns,
    store_verdict,
)


def test_oversized_finding_does_not_block_the_list_and_detail_is_lossless() -> None:
    db = sqlite3.connect(":memory:")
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
    store_verdict(db, VerdictRows("FAIL", 1, 1, 0, None, {}, rows, (), {}))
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


def test_long_summary_does_not_block_later_findings() -> None:
    db = sqlite3.connect(":memory:")
    entries = [
        {"id": "VIO-1", "rule": "R", "source": "a", "cause": "x" * 100_000},
        {"id": "VIO-2", "rule": "R", "source": "b", "cause": "other"},
    ]
    rows = tuple(Finding("R", row["source"], None, Basis.PROVEN, (), None, row) for row in entries)
    store_verdict(db, VerdictRows("FAIL", 1, 1, 0, None, {}, rows, (), {}))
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


def test_shared_paginator_keeps_rule_and_gap_shapes() -> None:
    db = sqlite3.connect(":memory:")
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
    store_verdict(db, rows)
    assert read_rules(db, Path("."), {}, "snap", None)["items"] == [
        {"rule": "R", "status": "UNKNOWN"}
    ]
    gap = read_unknowns(db, Path("."), {}, "snap", None)["items"][0]
    assert gap["reason"]["text"] == "reason"
    assert "finding_row" not in gap


def test_http_and_mcp_share_finding_detail(tmp_path: Path) -> None:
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
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "contract", "src"),
        lambda db: populate(db, topology, tmp_path, rows),
        "complete",
    )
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
        _ExplorerServer(snap, tmp_path, 0, assets_dir=assets) as server,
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
