# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The published verification result of a snapshot: the key `verification` of the stored frame."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any, cast

from .explorer_source import Row, _number, _text
from .explorer_store import SnapshotIdentity
from .explorer_verdict import _ANSWER_BYTES, _bounded, _Freshness, _freshness

# A list of the published result is paged. The names are read from the result, so a list that the
# core adds is paged at once. `packages` is the one list inside an object that grows with the run.
_NESTED = (("missing_packages", "packages"),)
_BIG_ROW = _ANSWER_BYTES // 4


def _slots(published: Row) -> list[tuple[str, str | None]]:
    """Every list of the result: `(name, None)`, or `(object, member)` for a nested list."""
    found: list[tuple[str, str | None]] = [
        (name, None) for name, value in published.items() if isinstance(value, list)
    ]
    found += [
        (name, member)
        for name, member in _NESTED
        if isinstance(nested := published.get(name), dict) and isinstance(nested.get(member), list)
    ]
    return found


def _rows(published: Row, slot: tuple[str, str | None]) -> list[Any]:
    name, member = slot
    return cast(
        "list[Any]", published[name] if member is None else cast("Row", published[name])[member]
    )


def _element(db: sqlite3.Connection, kind: str, name: object) -> str | None:
    """The id of the one element of this kind and name; `None` when none or several match."""
    if not isinstance(name, str):
        return None
    rows = db.execute("SELECT id FROM element WHERE kind=? AND name=?", (kind, name)).fetchall()
    return rows[0][0] if len(rows) == 1 else None


def _located_finding(db: sqlite3.Connection, finding: object) -> object:
    """A finding with the snapshot ids of its components and source module: the key of the core is a
    component id, the key of the snapshot is an element id, and the two differ."""
    if not isinstance(finding, dict):
        return finding
    module = finding.get("source")
    known = (
        isinstance(module, str)
        and db.execute("SELECT 1 FROM element WHERE id=?", (f"module:{module}",)).fetchone()
    )
    return finding | {
        "source_element": _element(db, "component", finding.get("source_component")),
        "target_element": _element(db, "component", finding.get("target_component")),
        "source_module_element": f"module:{module}" if known else None,
    }


def _verification(
    db: sqlite3.Connection, root: Path, args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    """The `verification` key of the stored frame, paged by row. Nothing is counted or decided here.

    `kind` is `current` only when the inputs of the snapshot match the tree now; any other
    snapshot is `historical`. A snapshot without the key (a Discovery) says `discovery`, no verdict.
    """
    row = db.execute("SELECT document FROM frame").fetchone()
    document = json.loads(row[0]) if row is not None else {}
    freshness = _freshness(db, root, current)
    published = document.get("verification") if isinstance(document, dict) else None
    if not isinstance(published, dict):
        return {"snapshot": snapshot, "kind": "discovery", "verification": None} | freshness
    row_text, _, part_text = (_text(args, "cursor", "0") or "0").partition(":")
    start, offset = int(row_text), int(part_text or 0)
    limit = _number(args, "limit", 25, 200)
    slots = _slots(published)
    # An older snapshot does not record the revision that it evaluated (no `contract_revision`; the
    # old name `contract_digest` does not count). It is never `current`, and none is made up for it.
    revision = published.get("revision")
    named = revision.get("contract_revision") if isinstance(revision, dict) else None
    identity_known = isinstance(named, str) and bool(named.strip())
    fresh = freshness["freshness"] == _Freshness.FRESH
    kind = "current" if fresh and identity_known else "historical"
    stated = document.get("rule_rationales")

    def rows_of(slot: tuple[str, str | None], count: int) -> list[Any]:
        found = _rows(published, slot)[start : start + count]
        return [_located_finding(db, row) for row in found] if slot == ("findings", None) else found

    # A row over this size is sent in parts: the text of the row is cut, not its structure, so a
    # list at any depth of the row stays whole after the parts are joined again.
    big = [
        json.dumps(row)
        for slot in slots
        for row in rows_of(slot, 1)
        if len(json.dumps(row)) > _BIG_ROW
    ]

    def answer(rows: int, size: int = 0) -> Row:
        """`rows` rows from `start`; with `size`, each big row at `start` is cut into parts."""
        page = dict(published)
        for slot in slots:
            found = rows_of(slot, rows)
            if size:
                found = [
                    {
                        "row_part": {
                            "offset": offset,
                            "text": json.dumps(row)[offset : offset + size],
                        }
                    }
                    if len(json.dumps(row)) > _BIG_ROW
                    else row
                    for row in found
                    if offset == 0 or len(json.dumps(row)) > _BIG_ROW
                ]
            name, member = slot
            page[name] = found if member is None else page[name] | {member: found}
        rest = size and any(len(text) > offset + size for text in big)
        taken = start + (1 if size else rows)
        more = any(len(_rows(published, slot)) > taken for slot in slots)
        names = {
            row["rule"]
            for name, member in slots
            if member is None
            for row in page[name]
            if isinstance(row, dict) and isinstance(row.get("rule"), str)
        }
        return {
            "snapshot": snapshot,
            "kind": kind,
            "rationales": {
                rule: stated[rule]
                for rule in sorted(names)
                if isinstance(stated, dict) and rule in stated
            },
            "verification": page | {"kind": kind},
            "identity_known": identity_known,
            "next_cursor": f"{start}:{offset + size}" if rest else str(taken) if more else None,
        } | freshness

    def fits(value: Row) -> bool:
        return len(json.dumps(value).encode()) <= _ANSWER_BYTES

    # A page over the byte budget is cut to fewer rows; the cursor names the next row. A row that
    # is alone over the budget comes in parts; the cursor `row:offset` names the next part.
    rows = limit
    while not offset and not fits(answer(rows)) and rows > 1:
        rows //= 2
    if not offset and fits(answer(rows)):
        return answer(rows)
    size = max((len(text) for text in big), default=1)
    while not fits(answer(1, size)) and size > 1:
        size //= 2
    return _bounded(answer(1, size))
