# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Validate Explorer arguments and reject unknown snapshot filters."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping
from enum import StrEnum
from pathlib import PurePosixPath

from ..records.source_paths import discovery_test_path


def hide_test_paths(db: sqlite3.Connection) -> int:
    """Scope one read connection before grouping, counting or paging its evidence."""
    slim = (
        db.execute(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
        ).fetchone()
        is not None
    )
    path_expr = "path" if slim else "json_extract(body,'$.path')"
    hidden = [
        key
        for key, path in db.execute(f"SELECT id,{path_expr} FROM main.element WHERE kind='module'")
        if path and discovery_test_path(PurePosixPath(path))
    ]
    if not hidden:
        return 0
    db.execute("CREATE TEMP TABLE hidden(id TEXT PRIMARY KEY) WITHOUT ROWID")
    db.execute(
        """WITH RECURSIVE tree(id) AS (
           SELECT value FROM json_each(?) UNION
           SELECT e.id FROM main.element e JOIN tree ON e.parent=tree.id)
           INSERT INTO hidden SELECT id FROM tree""",
        (json.dumps(hidden),),
    )
    db.execute("CREATE TEMP VIEW element AS SELECT * FROM main.element WHERE id NOT IN hidden")
    db.execute(
        """CREATE TEMP VIEW relation AS SELECT * FROM main.relation
           WHERE source NOT IN hidden AND (target IS NULL OR target NOT IN hidden)"""
    )
    return len(hidden)


class FindingFilter(StrEnum):
    """Query keys that distinguish a group request from an exact detail request."""

    MATCH = "match"
    GROUP_BY = "group_by"
    BINDING = "observed_binding"


class FindingGroup(StrEnum):
    """Grouping shared by the summary and its exact detail filter."""

    PAIR_CAUSE = "pair_cause"
    PAIR_BINDING = "pair_binding"


def text_arg(args: Mapping[str, object], name: str, default: str | None = None) -> str:
    """An omitted required argument and an explicit null are invalid."""
    value = args.get(name, default)
    if not isinstance(value, str) or len(value) > 4096:
        raise ValueError(f"invalid {name}")
    return value


def bool_arg(args: Mapping[str, object], name: str) -> bool:
    """Read an optional switch from MCP or its text form from HTTP."""
    raw = args.get(name, False)
    if isinstance(raw, bool):
        return raw
    if isinstance(raw, str) and raw.strip().lower() in {"true", "1", "yes"}:
        return True
    if isinstance(raw, str) and raw.strip().lower() in {"", "false", "0", "no"}:
        return False
    raise ValueError(f"invalid {name}: expected boolean")


def number_arg(args: Mapping[str, object], name: str, default: int, maximum: int) -> int:
    """Read an integer from MCP or its ASCII decimal form from HTTP."""
    value = args.get(name, default)
    if isinstance(value, str) and value.isascii() and value.isdecimal() and len(value) <= 10:
        value = int(value)
    if type(value) is not int or not 1 <= value <= maximum:
        raise ValueError(f"invalid {name}: expected 1..{maximum}")
    return value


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
