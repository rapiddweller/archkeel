# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Name why a rule is undecided, from `rule_verdict` and `rule_hold` in the Base store."""

from __future__ import annotations

import sqlite3

from ..records.locations import Row
from .projection import read_rule_holds

_HOLDS_SHOWN = 5
_GAP_IDS_SHOWN = 5


def with_causes(db: sqlite3.Connection, items: list[Row]) -> list[Row]:
    """Add `why_undecided` and the first `holds`. The generic `reason` only names the action."""
    rules = [str(item["rule"]) for item in items if isinstance(item.get("rule"), str)]
    if not rules:
        return items
    marks = ",".join("?" * len(rules))
    explained = {
        str(rule): str(why)
        for rule, why in db.execute(
            f"SELECT id, why_undecided FROM rule_verdict "
            f"WHERE id IN ({marks}) AND why_undecided IS NOT NULL",
            rules,
        )
    }
    held = read_rule_holds(db)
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


def _bounded(hold: Row) -> Row:
    """One hold can name hundreds of gaps. Show a few and say how many exist."""
    ids = hold.get("gap_ids")
    if not isinstance(ids, list) or len(ids) <= _GAP_IDS_SHOWN:
        return hold
    return hold | {
        "gap_ids": ids[:_GAP_IDS_SHOWN],
        "gap_ids_total": hold.get("gap_ids_total", len(ids)),
        "gap_ids_truncated": True,
    }
