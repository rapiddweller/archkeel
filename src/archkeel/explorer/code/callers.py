# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the direct callers of one definition for a page that shows another snapshot."""

from __future__ import annotations

import re
import sqlite3
from collections.abc import Callable
from contextlib import suppress
from enum import StrEnum
from pathlib import Path

from ..records.locations import Row
from ..records.rows import record_object, row_iter
from ..snapshot.store import open_snapshot
from ..source.call_evidence import CallQuery, read_calls
from ..source.call_paths import paths

_PAGE = 25
#: The source query starts three lines before the call.
_EXCERPT_LINES = 4
_CALLER = "caller"


class NoCallers(StrEnum):
    """Why an answer holds no list. An empty list alone proves nothing."""

    NOT_INDEXED = "not_indexed"


def read_callers(
    db: sqlite3.Connection,
    symbol: str,
    index: str,
    page: Path,
    cursor: str,
    summary: tuple[Row, frozenset[str]],
    source: Callable[[object], Row],
) -> Row:
    """Page the call sites of `symbol` in the index `index`.

    The cursor names its index, so a list never continues in another one. Each request reads the
    list again: two tabs cannot disturb each other.
    """
    offset = 0
    if cursor:
        token, sep, position = cursor.partition(":")
        if not (sep and position.isascii() and position.isdecimal() and len(position) <= 8):
            raise ValueError("invalid cursor")
        if token != index:
            raise ValueError("the files changed since the first page; load the callers again")
        offset = int(position)
    traced = paths(db, symbol=symbol, depth=1, summary=summary)
    rows = list(row_iter(traced["items"]))
    if not rows:
        return {"index": index, "reason": NoCallers.NOT_INDEXED}
    sites = [row for row in rows if row["role"] == _CALLER]
    shown = sites[offset : offset + _PAGE]
    with open_snapshot(page) as shown_page:
        items = [_site(row, shown_page, source) for row in shown]
    end = offset + len(shown)
    answer: Row = {
        "index": index,
        "reason": None,
        "items": items,
        "total": len(sites),
        "next_cursor": f"{index}:{end}" if end < len(sites) else None,
        "gaps": traced["gaps"],
    }
    if not cursor:
        name = str(record_object(rows[0]["symbol"])["name"])
        answer["unlinked"] = _unlinked(db, name.rpartition(".")[2])
    return answer


def _site(row: Row, page: sqlite3.Connection, source: Callable[[object], Row]) -> Row:
    caller = record_object(row["symbol"])
    [call] = row_iter(row["calls"])
    place = next(row_iter(call["locations"]))
    text: str | None = None
    # The file can change after the index check. The site stays, without its text.
    with suppress(ValueError):
        excerpt = source(place["reference"])
        start, lines, line = excerpt["start"], excerpt["lines"], place["line"]
        if isinstance(start, int) and isinstance(line, int) and isinstance(lines, list):
            # Only the line of the call: more lines show a neighbour function that is no caller.
            text = str(lines[line - start])
    known = page.execute("SELECT 1 FROM main.element WHERE id=?", (caller["id"],)).fetchone()
    return {
        "relation": call["relation"],
        "caller": caller["id"],
        "caller_name": caller["name"],
        "on_page": known is not None,
        "is_test": caller["is_test"],
        "path": place["path"],
        "line": place["line"],
        "resolution": call["resolution"],
        "detail": call.get("reason"),
        "text": text,
    }


def _unlinked(db: sqlite3.Connection, name: str) -> Row:
    """The written calls with this name and no known target: possible callers, no evidence."""
    word = re.compile(rf"(?<!\w){re.escape(name)}(?!\w)")
    found = read_calls(db, CallQuery(name))
    sites = [
        call
        for call in found["items"]
        if call["callee"] is None and word.search(call["expression"] or "")
    ]
    return {
        "total": len(sites),
        "truncated": found["truncated"],
        "items": [
            {
                "id": call["id"],
                "path": call["path"],
                "line": call["line"],
                "expression": call["expression"],
                "reason": call["reason"],
            }
            for call in sites[:_PAGE]
        ],
    }


def excerpt_arguments(reference: object) -> Row:
    """The bounded read that holds the line of a call."""
    return {"reference": reference, "limit": _EXCERPT_LINES}
