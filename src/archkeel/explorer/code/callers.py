# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the direct callers of one definition for a page that shows another snapshot."""

from __future__ import annotations

import re
import sqlite3
from collections.abc import Callable, Iterable
from contextlib import nullcontext
from enum import StrEnum
from pathlib import Path

from ..records.locations import Row
from ..records.rows import record_object, row_iter
from ..snapshot.store import open_snapshot
from ..source.call_evidence import CallQuery, read_calls
from ..source.call_paths import paths
from .outgoing_callers import linked_declarations, read_outgoing

_PAGE = 25
_MAX_PAGE = 250
_CALLER = "caller"
#: The longest source text of one call in an answer. A generated call chain can be very long.
_TEXT = 320
#: `paths` reports this for the callers of a caller. The list of the direct callers is complete.
_DEEPER = "depth_limit"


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
            definition_rows=_definition_rows,
            cut=_cut,
            not_indexed_reason=NoCallers.NOT_INDEXED,
            deeper_gap=_DEEPER,
        )
    if direction != "in":
        raise ValueError("invalid direction")
    with nullcontext(db) if same_page else open_snapshot(page) as shown_page:
        if not _same_definition(db, shown_page, symbol):
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        traced = paths(db, symbol=symbol, depth=1, summary=summary, stop_at_depth=True)
        rows = list(row_iter(traced["items"]))
        if not rows:
            return {"index": index, "reason": NoCallers.NOT_INDEXED}
        sites = [row for row in rows if row["role"] == _CALLER]
        shown = sites[offset : offset + page_size]
        caller_ids = [str(record_object(row["symbol"])["id"]) for row in shown]
        on_page_ids = set(_definition_rows(db, shown_page, caller_ids))
        items = [_site(row, on_page_ids) for row in shown]
        if len({item["relation"] for item in items}) != len(items):
            raise ValueError("duplicate call site identity")
        references = {
            str(item["reference"]): line for item in items if isinstance(line := item["line"], int)
        }
        texts = source(references) if references else {}
        off_page: list[tuple[Row, str]] = []
        for item in items:
            ref = str(item.pop("reference"))
            text = texts.get(ref)
            item["text"], item["text_cut"] = (
                _cut(text.strip()) if isinstance(text, str) else (None, False)
            )
            if not item["on_page"]:
                off_page.append((item, ref))
        if off_page:
            _attach_unavailable_contexts(db, shown_page, off_page)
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


def _definition_rows(
    db: sqlite3.Connection, page: sqlite3.Connection, keys: Iterable[str]
) -> dict[str, tuple[str, str, str | None]]:
    """Batch-verify `(name, kind, part)` matches between the displayed page and the live index."""
    unique = list(dict.fromkeys(keys))
    if not unique:
        return {}
    matched: dict[str, tuple[str, str, str | None]] = {}
    # Bind chunks of 450 because each ID list is passed twice (900 parameters total).
    for start in range(0, len(unique), 450):
        chunk = unique[start : start + 450]
        marks = ",".join("?" * len(chunk))
        shown = {
            str(r[0]): (r[1], r[2], r[3])
            for r in page.execute(
                f"SELECT id, name, kind, part FROM main.element WHERE id IN ({marks})", chunk
            )
        }
        if not shown:
            continue
        indexed: dict[str, list[tuple[object, object, object]]] = {}
        for r in db.execute(
            f"SELECT id, name, kind, part FROM main.element WHERE id IN ({marks}) "
            f"UNION ALL SELECT id, name, kind, part FROM code.code_element WHERE id IN ({marks})",
            (*chunk, *chunk),
        ):
            indexed.setdefault(str(r[0]), []).append((r[1], r[2], r[3]))
        for key, shown_row in shown.items():
            rows = indexed.get(key)
            if rows is not None and len(rows) == 1 and rows[0] == shown_row:
                name, kind, part = rows[0]
                matched[key] = (str(name), str(kind), None if part is None else str(part))
    return matched


def _same_definition(db: sqlite3.Connection, page: sqlite3.Connection, key: str) -> bool:
    return key in _definition_rows(db, page, (key,))


def _attach_unavailable_context(
    db: sqlite3.Connection, page: sqlite3.Connection, item: Row, ref: str
) -> None:
    """Explain why an off-page caller is unselectable and link only verified snapshot source."""
    _attach_unavailable_contexts(db, page, [(item, ref)])


def _attach_unavailable_contexts(
    db: sqlite3.Connection, page: sqlite3.Connection, entries: list[tuple[Row, str]]
) -> None:
    """Batch-attach unavailability reasons, enclosing names, and verified snapshot source state."""
    caller_ids = list(dict.fromkeys(str(item["caller"]) for item, _ in entries))
    page_ids: set[str] = set()
    code_parents: dict[str, str | None] = {}
    main_parents: dict[str, str | None] = {}
    for start in range(0, len(caller_ids), 900):
        chunk = caller_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        page_ids.update(
            str(r[0])
            for r in page.execute(f"SELECT id FROM main.element WHERE id IN ({marks})", chunk)
        )
        for r in db.execute(
            f"SELECT id, parent FROM code.code_element WHERE id IN ({marks})", chunk
        ):
            code_parents[str(r[0])] = r[1] if isinstance(r[1], str) else None
        missing_code = [cid for cid in chunk if cid not in code_parents]
        if missing_code:
            m_marks = ",".join("?" * len(missing_code))
            for r in db.execute(
                f"SELECT id, parent FROM main.element WHERE id IN ({m_marks})", missing_code
            ):
                main_parents[str(r[0])] = r[1] if isinstance(r[1], str) else None
    parent_ids = list(
        dict.fromkeys(
            pid
            for cid in caller_ids
            if isinstance(
                pid := code_parents[cid] if cid in code_parents else main_parents.get(cid), str
            )
            and pid.startswith(("definition:", "definition@"))
        )
    )
    code_names: dict[str, str] = {}
    main_names: dict[str, str] = {}
    for start in range(0, len(parent_ids), 900):
        chunk = parent_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for r in db.execute(f"SELECT id, name FROM code.code_element WHERE id IN ({marks})", chunk):
            if isinstance(r[1], str) and r[1]:
                code_names.setdefault(str(r[0]), r[1])
        for r in db.execute(f"SELECT id, name FROM main.element WHERE id IN ({marks})", chunk):
            if isinstance(r[1], str) and r[1]:
                main_names.setdefault(str(r[0]), r[1])
    source_refs = list(
        dict.fromkeys(
            ref
            for item, ref in entries
            if item["text"] is not None
            and isinstance(item.get("path"), str)
            and isinstance(item.get("line"), int)
        )
    )
    page_digests: dict[tuple[str, str, int], str] = {}
    index_digests: dict[tuple[str, str, int], set[str]] = {}
    # Bind chunks of 450 because each ref list is passed twice (900 parameters total).
    for start in range(0, len(source_refs), 450):
        chunk = source_refs[start : start + 450]
        marks = ",".join("?" * len(chunk))
        for ref_id, path, line, digest in page.execute(
            "SELECT l.ref_id, sf.path, l.line, sf.digest FROM main.location l "
            f"JOIN main.source_file sf ON sf.file_id=l.file_id WHERE l.ref_id IN ({marks})",
            chunk,
        ):
            if isinstance(digest, str) and digest:
                page_digests.setdefault((str(ref_id), str(path), int(line)), digest)
        for ref_id, path, line, digest in db.execute(
            "SELECT l.ref_id, sf.path, l.line, sf.digest FROM main.location l "
            f"JOIN main.source_file sf ON sf.file_id=l.file_id WHERE l.ref_id IN ({marks}) "
            "UNION ALL "
            "SELECT l.ref_id, sf.path, l.line, sf.digest FROM code.location l "
            f"JOIN code.source_file sf ON sf.file_id=l.file_id WHERE l.ref_id IN ({marks})",
            (*chunk, *chunk),
        ):
            if isinstance(digest, str) and digest:
                index_digests.setdefault((str(ref_id), str(path), int(line)), set()).add(digest)
    for item, ref in entries:
        caller_id = str(item["caller"])
        if caller_id in page_ids:
            item["unavailable_reason"] = "changed_since_scan"
        elif caller_id in code_parents:
            item["unavailable_reason"] = "missing_from_scan"
        else:
            item["unavailable_reason"] = "not_on_page"
        from_code = caller_id in code_parents
        parent_id = code_parents[caller_id] if from_code else main_parents.get(caller_id)
        if isinstance(parent_id, str) and parent_id.startswith(("definition:", "definition@")):
            enclosing = (
                code_names.get(parent_id) or main_names.get(parent_id)
                if from_code
                else main_names.get(parent_id) or code_names.get(parent_id)
            )
            if enclosing:
                item["enclosing_name"] = enclosing
        if item["text"] is None:
            item["source_state"] = "file_changed"
            continue
        path, line = item.get("path"), item.get("line")
        if not isinstance(path, str) or not isinstance(line, int):
            item["source_state"] = "index_only"
            continue
        key = (ref, path, line)
        page_digest = page_digests.get(key)
        if not page_digest:
            item["source_state"] = "index_only"
            continue
        digests = index_digests.get(key)
        if not digests or page_digest not in digests:
            item["source_state"] = "file_changed"
            continue
        item["source_state"] = "snapshot"
        item["source_reference"] = ref


def _cut(text: str) -> tuple[str, bool]:
    return text[:_TEXT], len(text) > _TEXT


def _site(row: Row, on_page_ids: set[str]) -> Row:
    caller = record_object(row["symbol"])
    [call] = row_iter(row["calls"])
    place = next(row_iter(call["locations"]))
    return {
        "relation": call["relation"],
        "caller": caller["id"],
        "caller_name": caller["name"],
        "on_page": str(caller["id"]) in on_page_ids,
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
    page = {
        str(item["relation"]): item for item in items if item["resolution"] == "source_candidate"
    }
    if not page:
        return
    for key, (decl_id, _, origin) in linked_declarations(
        db, list(page), same_page=same_page
    ).items():
        if decl_id == symbol:
            item = page[key]
            item["declaration_id"] = symbol
            item["declaration_origin"] = origin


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
