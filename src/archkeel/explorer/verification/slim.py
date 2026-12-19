# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read typed Rust Base verification tables without decoding a frame blob."""

from __future__ import annotations

import json
import sqlite3

from ..records.locations import Row
from ..records.rows import has_table


def is_slim(db: sqlite3.Connection) -> bool:
    """True when `db` uses the Rust slim Base store schema (`snapshot_meta`)."""
    return has_table(db, "snapshot_meta")


def body_column(db: sqlite3.Connection, table: str) -> str:
    """Return the JSON payload column name for `table` across legacy and slim schemas."""
    return "body_json" if is_slim(db) and table in ("violation", "gap", "rule_verdict") else "body"


def slim_stored_verdict(db: sqlite3.Connection) -> tuple[str, int, int, int, str | None] | None:
    """Read `(status, exit_code, rules_violated, unknown_rules, contract_digest)`."""
    row = db.execute(
        "SELECT s.status, s.exit_code, s.rules_violated, s.unknown_rules, m.contract_digest "
        "FROM verification_summary s JOIN snapshot_meta m ON m.complete=1 LIMIT 1"
    ).fetchone()
    return None if row is None else tuple(row)


def slim_presentation(db: sqlite3.Connection, status: str, no_premises: str) -> Row:
    """Read the verdict presentation view from `verification_summary`."""
    row = db.execute("SELECT verdict_view_json FROM verification_summary LIMIT 1").fetchone()
    if row is not None and row[0]:
        view: Row = json.loads(row[0])
        return view | {"status": status}
    return {"status": status, "label": None, "premise_ids": None, "reason": no_premises}


def slim_saved_identity(db: sqlite3.Connection) -> tuple[object, ...] | None:
    """Read `(revision, source, contract)` equivalent from `snapshot_meta`."""
    if is_slim(db):
        row = db.execute(
            "SELECT built_at_head, evidence_key, contract_revision "
            "FROM snapshot_meta WHERE complete=1"
        ).fetchone()
        return None if row is None else tuple(row)
    if has_table(db, "snapshot"):
        row = db.execute("SELECT revision,source,contract FROM snapshot").fetchone()
        return None if row is None else tuple(row)
    return None


def load_window_document(db: sqlite3.Connection, *, draft: bool) -> Row:
    """Reconstruct the bounded window projection dict from typed Rust Base tables."""
    windows: dict[str, list[Row]] = {}
    for rule, raw_body in db.execute(
        "SELECT rule, body_json FROM verification_window ORDER BY rule, id"
    ):
        windows.setdefault(rule, []).append(json.loads(raw_body))
    if draft:
        inventory = {
            rule: json.loads(raw_body)
            for rule, raw_body in db.execute("SELECT rule, body_json FROM window_inventory")
        }
        return {"windows": windows, "window_inventory": inventory}
    rules = {
        rule: [kind, status]
        for rule, kind, status in db.execute("SELECT id, kind, status FROM rule_verdict")
    }
    rule_windows = {
        rule: json.loads(raw_body) if raw_body else {"ids": json.loads(raw_ids)}
        for rule, raw_ids, raw_body in db.execute(
            "SELECT rule, ids_json, body_json FROM rule_window"
        )
    }
    locations = {
        ref_id: {
            "path": path,
            "line": line,
            **({"end_line": end_line} if end_line is not None else {}),
            **({"column": col} if col is not None else {}),
        }
        for ref_id, path, line, end_line, col in db.execute(
            "SELECT l.ref_id, sf.path, l.line, l.end_line, l.col "
            "FROM location l JOIN source_file sf ON sf.file_id=l.file_id"
        )
    }
    collection_gaps = [
        json.loads(raw_body)
        for (raw_body,) in db.execute("SELECT body_json FROM collection_gap ORDER BY seq")
    ]
    coverage = []
    for (
        part,
        language,
        head,
        dirty,
        src_digest,
        s_source,
        s_windows,
        s_calls,
        entry_json,
        sel_json,
        lim_json,
        gap_ids_json,
    ) in db.execute(
        "SELECT part, language, built_at_head, built_dirty, source_digest, "
        "state_source, state_windows, state_source_calls, entry_points_json, "
        "selected_files_json, source_call_limitations_json, gap_ids_json "
        "FROM coverage_part ORDER BY part"
    ):
        entry: Row = {
            "part": part or None,
            "language": language,
            "snapshot": {"git_head": head, "dirty": None if dirty is None else bool(dirty)},
            "source_digest": src_digest,
            "states": {
                "source": s_source,
                "windows": s_windows,
                "source_calls": s_calls,
            },
            "entry_points": json.loads(entry_json) if entry_json else [],
            "selected_files": json.loads(sel_json) if sel_json else [],
            "source_call_limitations": json.loads(lim_json) if lim_json else [],
            "gaps": json.loads(gap_ids_json) if gap_ids_json else [],
        }
        coverage.append(entry)
    premises: dict[str, list[Row]] = {}
    for rule, raw_body in db.execute("SELECT rule, body_json FROM rule_premise ORDER BY rule, seq"):
        premises.setdefault(rule, []).append(json.loads(raw_body))
    indirect: dict[str, list[Row]] = {}
    for part, site_id, raw_body in db.execute(
        "SELECT part, site_id, body_json FROM rust_indirect_call ORDER BY seq"
    ):
        key = str(part or site_id or "")
        indirect.setdefault(key, []).append(json.loads(raw_body))
    return {
        "windows": windows,
        "rules": rules,
        "rule_windows": rule_windows,
        "locations": locations,
        "collection_gaps": collection_gaps,
        "coverage": coverage,
        "premises": premises or None,
        "rust_indirect_calls": indirect or None,
    }
