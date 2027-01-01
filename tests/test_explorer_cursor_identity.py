# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Checks that grouped findings, finding detail and limitations bind snapshot identity."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path

import pytest

from archkeel.explorer.verification.finding_pages import finding_detail, snapshot_meta_identity
from archkeel.explorer.verification.limitations import read_limitations
from archkeel.explorer.verification.results import grouped_findings


def _db() -> sqlite3.Connection:
    db = sqlite3.connect(":memory:")
    db.execute(
        "CREATE TABLE snapshot_meta (complete INTEGER, artifact_kind TEXT, built_at_head TEXT, "
        "evidence_key TEXT, decision_key TEXT, contract_digest TEXT, limitations_recorded INTEGER)"
    )
    db.execute(
        "INSERT INTO snapshot_meta VALUES (1, 'verification', 'head1', 'ev1', 'dec1', 'dig1', 1)"
    )
    db.execute(
        "CREATE TABLE verification_summary (status TEXT, exit_code INTEGER, "
        "rules_violated INTEGER, unknown_rules INTEGER, verdict_view_json TEXT, premise TEXT)"
    )
    db.execute("INSERT INTO verification_summary VALUES ('FAIL', 1, 2, 0, NULL, NULL)")
    db.execute(
        "CREATE TABLE violation (id TEXT PRIMARY KEY, finding_id TEXT, rule TEXT, "
        "source_component TEXT, target_component TEXT, cause TEXT, observed_binding TEXT, "
        "body_json TEXT)"
    )
    for row_id, consumer, cause in (
        ("v:1", "c1", "forbidden"),
        ("v:2", "c2", "other"),
    ):
        body = {
            "id": row_id,
            "rule": "R1",
            "status": "FAIL",
            "source_component": consumer,
            "target_component": "p1",
            "cause": cause,
            "evidence": ["EVD-1"],
            "fact_ids": [],
            "locations": [],
        }
        db.execute(
            "INSERT INTO violation VALUES (?, ?, 'R1', ?, 'p1', ?, NULL, ?)",
            (row_id, row_id, consumer, cause, json.dumps(body)),
        )
    db.execute("CREATE TABLE rationale (rule TEXT PRIMARY KEY, text TEXT)")
    db.execute("INSERT INTO rationale VALUES ('R1', 'keep boundary')")
    db.execute(
        "CREATE TABLE limitation (seq INTEGER, producer TEXT, cause TEXT, producer_version TEXT, "
        "reason TEXT, code TEXT, file TEXT, line INTEGER, col INTEGER, evidence_ids_json TEXT)"
    )
    for i in range(3):
        db.execute(
            "INSERT INTO limitation VALUES "
            "(?, 'python', 'diag', '1.0', 'r', NULL, 'a.py', ?, 0, '[]')",
            (i, i),
        )
    return db


@pytest.mark.parametrize(
    ("column", "value"),
    [
        ("built_at_head", "head2"),
        ("evidence_key", "ev2"),
        ("decision_key", "dec2"),
        ("built_at_head", None),
    ],
)
def test_grouped_findings_cursor_refuses_changed_snapshot_identity(
    column: str, value: str | None
) -> None:
    db = _db()
    first = grouped_findings(db, Path("."), {"group_by": "pair_cause", "limit": 1}, "snap", None)
    cursor = first["next_cursor"]
    assert isinstance(cursor, str) and ":" in cursor
    second = grouped_findings(
        db, Path("."), {"group_by": "pair_cause", "limit": 1, "cursor": cursor}, "snap", None
    )
    assert second["items"] and second["items"] != first["items"]
    db.execute(f"UPDATE snapshot_meta SET {column}=?", (value,))
    with pytest.raises(ValueError, match="cursor"):
        grouped_findings(
            db, Path("."), {"group_by": "pair_cause", "limit": 1, "cursor": cursor}, "snap", None
        )


def test_finding_detail_and_limitations_cursors_bind_snapshot_identity() -> None:
    db = _db()
    assert snapshot_meta_identity(db) == ("head1", "ev1", "dec1")

    # Limitations cursor binds all three identity columns.
    lim_cursor = read_limitations(db, Path("."), {"limit": 1}, "snap", None)["next_cursor"]
    assert isinstance(lim_cursor, str) and "." in lim_cursor
    assert read_limitations(db, Path("."), {"limit": 1, "cursor": lim_cursor}, "snap", None)[
        "items"
    ]

    # Finding detail scope changes when snapshot identity changes.
    detail_same = finding_detail(db, "snap", "v:1", "")
    assert detail_same["offset"] == 0

    db.execute("UPDATE snapshot_meta SET built_at_head='head2'")
    assert snapshot_meta_identity(db) == ("head2", "ev1", "dec1")
    with pytest.raises(ValueError, match="cursor"):
        read_limitations(db, Path("."), {"limit": 1, "cursor": lim_cursor}, "snap", None)

    # Forged detail cursor for the old identity scope is refused after identity change.
    db.execute("UPDATE snapshot_meta SET built_at_head='head1'")
    from archkeel.explorer.records.pages import cursor_scope

    old_scope = cursor_scope("snap", "finding_detail", snapshot_meta_identity(db), "v:1")
    assert finding_detail(db, "snap", "v:1", f"{old_scope}:1")["offset"] == 1
    db.execute("UPDATE snapshot_meta SET built_at_head='head2'")
    with pytest.raises(ValueError, match="cursor"):
        finding_detail(db, "snap", "v:1", f"{old_scope}:1")
