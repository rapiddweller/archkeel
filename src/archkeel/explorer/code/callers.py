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
#: The longest source text of one call in an answer. A generated call chain can be very long.
_TEXT = 320
#: `paths` reports this for the callers of a caller. The list of the direct callers is complete.
_DEEPER = "depth_limit"
_NAMED = "SELECT name, kind FROM main.element WHERE id=:id"
_NAMED_IN_INDEX = f"{_NAMED} UNION ALL SELECT name, kind FROM code.code_element WHERE id=:id"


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
    with open_snapshot(page) as shown_page:
        if not _same_definition(db, shown_page, symbol):
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        traced = paths(db, symbol=symbol, depth=1, summary=summary)
        rows = list(row_iter(traced["items"]))
        if not rows:
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        sites = [row for row in rows if row["role"] == _CALLER]
        shown = sites[offset : offset + _PAGE]
        items = [_site(row, db, shown_page, source) for row in shown]
    end = offset + len(shown)
    gaps, coverage = traced["gaps"], record_object(traced["coverage"])
    if isinstance(gaps, list):
        gaps = [gap for gap in gaps if gap != _DEEPER]
    answer: Row = {
        "index": index,
        "reason": None,
        "items": items,
        "total": len(sites),
        "next_cursor": f"{index}:{end}" if end < len(sites) else None,
        "gaps": gaps,
        "limitations": coverage["call_coverage_limitations"],
        "limitations_total": coverage["call_coverage_limitations_total"],
    }
    if not cursor:
        name = str(record_object(rows[0]["symbol"])["name"])
        answer["unlinked"] = _unlinked(db, name.rpartition(".")[2])
    return answer


def _same_definition(db: sqlite3.Connection, page: sqlite3.Connection, key: str) -> bool:
    """A Java or Kotlin ID holds a path and an offset, so an edit can give it to another name."""
    shown = page.execute(_NAMED, {"id": key}).fetchone()
    return shown is not None and shown == db.execute(_NAMED_IN_INDEX, {"id": key}).fetchone()


def _cut(text: str) -> tuple[str, bool]:
    return text[:_TEXT], len(text) > _TEXT


def _site(
    row: Row, db: sqlite3.Connection, page: sqlite3.Connection, source: Callable[[object], Row]
) -> Row:
    caller = record_object(row["symbol"])
    [call] = row_iter(row["calls"])
    place = next(row_iter(call["locations"]))
    text: str | None = None
    cut = False
    # The file can change after the index check. The site stays, without its text.
    with suppress(ValueError):
        excerpt = source(place["reference"])
        start, lines, line = excerpt["start"], excerpt["lines"], place["line"]
        if isinstance(start, int) and isinstance(line, int) and isinstance(lines, list):
            # Only the line of the call: more lines show a neighbour function that is no caller.
            text, cut = _cut(str(lines[line - start]).strip())
    return {
        "relation": call["relation"],
        "caller": caller["id"],
        "caller_name": caller["name"],
        "on_page": _same_definition(db, page, str(caller["id"])),
        "is_test": caller["is_test"],
        "path": place["path"],
        "line": place["line"],
        "resolution": call["resolution"],
        "detail": call.get("reason"),
        "text": text,
        "text_cut": cut,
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
    items = []
    for call in sites[:_PAGE]:
        expression, cut = _cut(call["expression"])
        items.append(
            {
                "id": call["id"],
                "path": call["path"],
                "line": call["line"],
                "expression": expression,
                "expression_cut": cut,
                "reason": call["reason"],
            }
        )
    return {"total": len(sites), "truncated": found["truncated"], "items": items}


def excerpt_arguments(reference: object) -> Row:
    """The bounded read that holds the line of a call."""
    return {"reference": reference, "limit": _EXCERPT_LINES}
