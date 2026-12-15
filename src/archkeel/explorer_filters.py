# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Refuse a filter that no snapshot row can match, so an empty page means "none found"."""

from __future__ import annotations

import json
import sqlite3
from enum import StrEnum


class FindingFilter(StrEnum):
    """Query keys that distinguish a group request from an exact detail request."""

    MATCH = "match"
    GROUP_BY = "group_by"


class FindingGroup(StrEnum):
    """Grouping shared by the summary and its exact detail filter."""

    PAIR_CAUSE = "pair_cause"


def require_component(db: sqlite3.Connection, component: str) -> None:
    """Refuse a component ID that the snapshot does not hold."""
    if (
        component
        and not db.execute(
            "SELECT 1 FROM element WHERE id=?", (f"component:{component}",)
        ).fetchone()
    ):
        raise ValueError(f"unknown component: {component}")


def require_rule(db: sqlite3.Connection, rule: str) -> None:
    """Refuse a rule ID that the stored verdict does not hold."""
    if rule and not db.execute("SELECT 1 FROM rule_verdict WHERE id=?", (rule,)).fetchone():
        raise ValueError(f"unknown rule: {rule}")


def require_window_cursor(cursor: str) -> None:
    """Refuse a `windows` cursor that no earlier page can have returned."""
    if not cursor:
        return
    try:
        key = json.loads(cursor)
    except ValueError:
        key = None
    if not (isinstance(key, list) and len(key) == 2 and all(isinstance(i, str) for i in key)):
        raise ValueError("invalid cursor: use next_cursor of the previous page")
