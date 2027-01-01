# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the direct callers of one definition for a page that shows another snapshot."""

from __future__ import annotations

import re
import sqlite3
from collections.abc import Callable
from enum import StrEnum
from pathlib import Path

from ..records.locations import Row
from ..records.rows import record_object, row_iter
from ..snapshot.store import open_snapshot
from ..source.call_evidence import CallQuery, read_calls
from ..source.call_paths import paths
from .outgoing_callers import read_outgoing

_PAGE = 25
_MAX_PAGE = 250
_CALLER = "caller"
#: The longest source text of one call in an answer. A generated call chain can be very long.
_TEXT = 320
#: `paths` reports this for the callers of a caller. The list of the direct callers is complete.
_DEEPER = "depth_limit"
_NAMED = "SELECT name, kind, part FROM main.element WHERE id=:id"
_NAMED_IN_INDEX = f"{_NAMED} UNION ALL SELECT name, kind, part FROM code.code_element WHERE id=:id"


class NoCallers(StrEnum):
    """Why an answer holds no list. An empty list alone proves nothing."""

    NOT_INDEXED = "not_indexed"


def _parse_cursor(cursor: str, index: str) -> int:
    if not cursor:
        return 0
    token, sep, position = cursor.partition(":")
    if not (sep and position.isascii() and position.isdecimal() and len(position) <= 8):
        raise ValueError("invalid cursor")
    if token != index:
        raise ValueError("the files changed since the first page; load the callers again")
    return int(position)


def read_callers(
    db: sqlite3.Connection,
    symbol: str,
    index: str,
    page: Path,
    cursor: str,
    summary: tuple[Row, frozenset[str]],
    source: Callable[[dict[str, int]], Row],
    *,
    same_page: bool,
    direction: str = "in",
    limit: int | None = None,
) -> Row:
    """Page the direct call sites of `symbol` in the index `index`.

    The cursor names its index, so a list never continues in another one. Each request reads the
    list again: two tabs cannot disturb each other.
    """
    if limit is not None and (type(limit) is not int or not 1 <= limit <= _MAX_PAGE):
        raise ValueError("invalid limit: expected 1..250")
    page_size = _PAGE if limit is None else limit
    offset = _parse_cursor(cursor, index)
    if direction == "out":
        return read_outgoing(
            db,
            symbol,
            index,
            page,
            offset,
            page_size,
            summary,
            source,
            same_page=same_page,
            definition_row=_definition_row,
            cut=_cut,
            not_indexed_reason=NoCallers.NOT_INDEXED,
            deeper_gap=_DEEPER,
        )
    if direction != "in":
        raise ValueError("invalid direction")
    with open_snapshot(page) as shown_page:
        if not _same_definition(db, shown_page, symbol):
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        traced = paths(db, symbol=symbol, depth=1, summary=summary)
        rows = list(row_iter(traced["items"]))
        if not rows:
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        sites = [row for row in rows if row["role"] == _CALLER]
        shown = sites[offset : offset + page_size]
        items = [_site(row, db, shown_page) for row in shown]
        if len({item["relation"] for item in items}) != len(items):
            raise ValueError("duplicate call site identity")
        references = {
            str(item["reference"]): line for item in items if isinstance(line := item["line"], int)
        }
        texts = source(references) if references else {}
        for item in items:
            ref = str(item.pop("reference"))
            text = texts.get(ref)
            item["text"], item["text_cut"] = (
                _cut(text.strip()) if isinstance(text, str) else (None, False)
            )
            if not item["on_page"]:
                _attach_unavailable_context(db, shown_page, item, ref)
        _mark_declarations(db, symbol, items, same_page=same_page)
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


def _definition_row(
    db: sqlite3.Connection, page: sqlite3.Connection, key: str
) -> tuple[str, str, str | None] | None:
    """A Java or Kotlin ID holds a path and an offset, so an edit can give it to another name."""
    shown = page.execute(_NAMED, {"id": key}).fetchone()
    if shown is None:
        return None
    indexed = db.execute(_NAMED_IN_INDEX, {"id": key}).fetchall()
    if len(indexed) != 1 or tuple(shown) != tuple(indexed[0]):
        return None
    name, kind, part = indexed[0]
    return (str(name), str(kind), None if part is None else str(part))


def _same_definition(db: sqlite3.Connection, page: sqlite3.Connection, key: str) -> bool:
    return _definition_row(db, page, key) is not None


def _attach_unavailable_context(
    db: sqlite3.Connection, page: sqlite3.Connection, item: Row, ref: str
) -> None:
    """Explain why an off-page caller is unselectable and link only verified snapshot source."""
    caller_id = str(item["caller"])
    if page.execute("SELECT 1 FROM main.element WHERE id=?", (caller_id,)).fetchone() is not None:
        item["unavailable_reason"] = "changed_since_scan"
    elif db.execute("SELECT 1 FROM code.code_element WHERE id=?", (caller_id,)).fetchone():
        item["unavailable_reason"] = "missing_from_scan"
    else:
        item["unavailable_reason"] = "not_on_page"
    # Resolve the caller's parent from the same store (code first when present) to match outer name.
    code_parent = db.execute(
        "SELECT parent FROM code.code_element WHERE id=?", (caller_id,)
    ).fetchone()
    from_code = code_parent is not None
    parent_row = (
        code_parent
        if from_code
        else db.execute("SELECT parent FROM main.element WHERE id=?", (caller_id,)).fetchone()
    )
    if (
        parent_row is not None
        and isinstance(parent_id := parent_row[0], str)
        and parent_id.startswith(("definition:", "definition@"))
    ):
        order = (
            "SELECT name FROM code.code_element WHERE id=:id "
            "UNION ALL SELECT name FROM main.element WHERE id=:id LIMIT 1"
            if from_code
            else "SELECT name FROM main.element WHERE id=:id "
            "UNION ALL SELECT name FROM code.code_element WHERE id=:id LIMIT 1"
        )
        enclosing = db.execute(order, {"id": parent_id}).fetchone()
        if enclosing is not None and isinstance(enclosing[0], str) and enclosing[0]:
            item["enclosing_name"] = enclosing[0]
    if item["text"] is None:
        item["source_state"] = "file_changed"
        return
    path, line = item.get("path"), item.get("line")
    if not isinstance(path, str) or not isinstance(line, int):
        item["source_state"] = "index_only"
        return
    page_loc = page.execute(
        "SELECT sf.digest FROM main.location l "
        "JOIN main.source_file sf ON sf.file_id=l.file_id "
        "WHERE l.ref_id=? AND sf.path=? AND l.line=?",
        (ref, path, line),
    ).fetchone()
    if page_loc is None or not isinstance(page_loc[0], str) or not page_loc[0]:
        item["source_state"] = "index_only"
        return
    index_loc = db.execute(
        "SELECT sf.digest FROM main.location l "
        "JOIN main.source_file sf ON sf.file_id=l.file_id "
        "WHERE l.ref_id=? AND sf.path=? AND l.line=? "
        "UNION ALL "
        "SELECT sf.digest FROM code.location l "
        "JOIN code.source_file sf ON sf.file_id=l.file_id "
        "WHERE l.ref_id=? AND sf.path=? AND l.line=?",
        (ref, path, line, ref, path, line),
    ).fetchall()
    # Reject stale snapshot source if the live index recorded a different file digest.
    digests = {str(row[0]) for row in index_loc if row[0]}
    if not digests or page_loc[0] not in digests:
        item["source_state"] = "file_changed"
        return
    item["source_state"] = "snapshot"
    item["source_reference"] = ref


def _cut(text: str) -> tuple[str, bool]:
    return text[:_TEXT], len(text) > _TEXT


def _site(row: Row, db: sqlite3.Connection, page: sqlite3.Connection) -> Row:
    caller = record_object(row["symbol"])
    [call] = row_iter(row["calls"])
    place = next(row_iter(call["locations"]))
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
        "reference": place["reference"],
    }


def _mark_declarations(
    db: sqlite3.Connection, symbol: str, items: list[Row], *, same_page: bool
) -> None:
    """Keep the live index and the displayed scan distinct, even for the same site ID."""
    page = {item["relation"]: item for item in items if item["resolution"] == "source_candidate"}
    if not page:
        return
    marks = ",".join("?" * len(page))
    # A code call can supersede an unresolved call while keeping the scan's declaration.
    # Match navigation.rs: duplicate, unverified, dangling or ambiguous links stay open.
    rows = db.execute(
        "WITH calls AS MATERIALIZED ("
        f"SELECT r.id, r.part, r.fact_id FROM main.relation r WHERE r.id IN ({marks}) "
        "AND NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
        f"UNION ALL SELECT id, part, fact_id FROM code.code_relation WHERE id IN ({marks})), "
        "links AS ("
        "SELECT r.part, r.body, 1 AS scanned FROM main.relation r "
        "WHERE r.kind='source_call' AND NOT EXISTS "
        "(SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
        "UNION ALL SELECT part, body, 0 AS scanned FROM code.code_relation "
        "WHERE kind='source_call'), "
        "elements AS ("
        "SELECT id, part, fact_id FROM main.element "
        "UNION ALL SELECT id, part, fact_id FROM code.code_element) "
        "SELECT c.id, max(h.scanned) FROM calls c "
        "JOIN links h ON c.part IS h.part AND c.fact_id=json_extract(h.body,'$.call_id') "
        "LEFT JOIN elements e ON e.part IS h.part "
        "AND e.fact_id=json_extract(h.body,'$.declaration_id') "
        "WHERE c.fact_id IS NOT NULL AND c.fact_id!='' "
        "GROUP BY c.id "
        "HAVING count(*)=1 AND count(e.id)=1 AND min(e.id)=? "
        "AND min(coalesce(json_extract(h.body,'$.trust'),''))='linked'",
        (*page, *page, symbol),
    )
    for key, scanned in rows:
        item = page[key]
        item["declaration_id"] = symbol
        item["declaration_origin"] = "snapshot" if same_page and scanned else "index"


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
