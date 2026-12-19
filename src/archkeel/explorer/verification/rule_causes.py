# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Name why a rule is undecided, from the cause that the core frame already holds."""

from __future__ import annotations

import json
import sqlite3

from ..records.locations import Row
from ..records.rows import has_table

_HOLDS_SHOWN = 5
_GAP_IDS_SHOWN = 5


def with_causes(db: sqlite3.Connection, items: list[Row]) -> list[Row]:
    """Add `why_undecided` and the first `holds`. The generic `reason` only names the action."""
    if has_table(db, "snapshot_meta"):
        explained = {
            rule: why
            for rule, why in db.execute(
                "SELECT id, why_undecided FROM rule_verdict WHERE why_undecided IS NOT NULL"
            )
        }
        held: dict[str, list[Row]] = {}
        for rule, cause, detail, raw_ids, total in db.execute(
            "SELECT rule, cause, detail, gap_ids_json, gap_ids_total "
            "FROM rule_hold ORDER BY rule, seq"
        ):
            hold: Row = {"kind": cause}
            if detail is not None:
                hold["reason"] = detail
            ids = json.loads(raw_ids) if raw_ids else []
            if ids:
                hold["gap_ids"] = ids
            if total and len(ids) < total:
                hold["gap_ids_total"] = total
                hold["gap_ids_truncated"] = True
            held.setdefault(rule, []).append(hold)
        return [
            item
            | {
                key: value
                for key, value in (
                    ("why_undecided", explained.get(str(item["rule"]))),
                    (
                        "holds",
                        [_bounded(h) for h in held.get(str(item["rule"]), [])[:_HOLDS_SHOWN]],
                    ),
                    ("holds_total", len(held.get(str(item["rule"]), []))),
                )
                if value
            }
            for item in items
        ]
    if not db.execute("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='frame'").fetchone():
        return items
    why, holds = db.execute(
        "SELECT json_extract(document,'$.explained'), json_extract(document,'$.rule_holds') "
        "FROM frame"
    ).fetchone()
    explained = json.loads(why or "{}")
    held = json.loads(holds or "{}")
    return [
        item
        | {
            key: value
            for key, value in (
                ("why_undecided", explained.get(str(item["rule"]))),
                ("holds", [_bounded(h) for h in held.get(str(item["rule"]), [])[:_HOLDS_SHOWN]]),
                ("holds_total", len(held.get(str(item["rule"]), []))),
            )
            if value
        }
        for item in items
    ]


def _bounded(hold: Row) -> Row:
    """One hold can name hundreds of gaps. Show a few and say how many exist."""
    ids = hold.get("gap_ids")
    if not isinstance(ids, list) or len(ids) <= _GAP_IDS_SHOWN:
        return hold
    return hold | {
        "gap_ids": ids[:_GAP_IDS_SHOWN],
        "gap_ids_total": len(ids),
        "gap_ids_truncated": True,
    }
