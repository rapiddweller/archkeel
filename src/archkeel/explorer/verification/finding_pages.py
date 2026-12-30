# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep oversized finding rows navigable and page their complete projected detail."""

import json
import sqlite3

from ..records.filters import text_arg
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, cursor_scope, detail_page, parse_cursor
from .finding import present_finding


def compact_finding(row: Row, row_id: str) -> Row:
    """Replace only oversized rows with an explicitly incomplete, independently addressable row."""
    row = row | {"finding_row": row_id}
    if len(json.dumps(row).encode()) <= ANSWER_BYTES // 2:
        return row
    fields = (
        "id",
        "rule",
        "status",
        "source_component",
        "target_component",
        "source",
        "target",
        "observed_binding",
        "contract_declaration",
        "cause",
        "basis",
        "subject",
        "at",
        "origin",
        "finding_row",
    )
    result: Row = {}
    truncated: list[str] = []
    for key in fields:
        if key not in row:
            continue
        value = row[key]
        if len(json.dumps(value).encode()) > 256:
            truncated.append(key)
            if key in ("rule", "source", "cause", "subject"):
                result[key] = value[:32] if isinstance(value, str) else ""
            elif key in ("id", "source_component", "target_component", "target"):
                result[key] = None
        else:
            result[key] = value
    result.update({"evidence": [], "locations": [], "detail_truncated": True})
    if truncated:
        result["summary_truncated_fields"] = truncated
    for key in ("evidence", "locations", "fact_ids", "source_references"):
        if isinstance(value := row.get(key), list):
            result[f"{key}_total"] = len(value)
    return result


def snapshot_meta_identity(db: sqlite3.Connection) -> tuple[object, ...]:
    """Return the commit and input keys recorded in the complete `snapshot_meta` row."""
    row = db.execute(
        "SELECT built_at_head, evidence_key, decision_key FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    return () if row is None else tuple(row)


def finding_detail(db: sqlite3.Connection, snapshot: str, row_id: str, cursor: str) -> Row:
    """Return one part of the JSON encoding of the complete projected finding."""
    stored = db.execute("SELECT body_json FROM violation WHERE id=?", (row_id,)).fetchone()
    if stored is None:
        raise ValueError("unknown finding detail row")
    text = json.dumps(present_finding(db, json.loads(stored[0])))
    scope = cursor_scope(snapshot, "finding_detail", snapshot_meta_identity(db), row_id)
    return detail_page(snapshot, row_id, text, cursor, scope)


def verification_cursor(
    db: sqlite3.Connection, args: Row, snapshot: str, *, paged: bool
) -> tuple[str, int, int]:
    """Return the scope, the first row and the text offset in this row.

    `scope:row` selects a page and `scope:row.offset` a later part of one big row."""
    # A rescan can publish other inputs under the same file name.
    identity = snapshot_meta_identity(db)
    scope = cursor_scope(snapshot, "verification", identity, text_arg(args, "gap_order", ""))
    row, is_part, part = text_arg(args, "cursor", "").partition(".")
    # SQLite indices have 64 bits. A Discovery has one page, so each cursor is refused.
    total = 2**63 if paged else 0
    start = parse_cursor(row, scope, total, "verification")
    if not is_part:
        return scope, start, 0
    return (
        scope,
        start,
        parse_cursor(f"{row.partition(':')[0]}:{part}", scope, total, "verification"),
    )
