# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The published verification result of a snapshot: the key `verification` of the stored frame."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path

from .explorer_source import Row, _number, _text
from .explorer_store import SnapshotIdentity
from .explorer_verdict import _ANSWER_BYTES, _bounded, _Freshness, _freshness

_LISTS = ("findings", "gaps", "unknown", "premises")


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
    start = int(_text(args, "cursor", "0") or 0)
    limit = _number(args, "limit", 25, 200)
    summary = {key: value for key, value in published.items() if key not in _LISTS}
    kind = "current" if freshness["freshness"] == _Freshness.FRESH else "historical"
    stated = document.get("rule_rationales")

    def answer(rows: int) -> Row:
        pages = {name: published.get(name, [])[start : start + rows] for name in _LISTS}
        pages["findings"] = [_located_finding(db, row) for row in pages["findings"]]
        more = any(len(published.get(name, [])) > start + rows for name in _LISTS)
        rules = {
            row["rule"]
            for name in _LISTS
            for row in pages[name]
            if isinstance(row, dict) and row.get("rule")
        }
        return {
            "snapshot": snapshot,
            "kind": kind,
            "rationales": {
                rule: stated[rule]
                for rule in sorted(rules)
                if isinstance(stated, dict) and rule in stated
            },
            "verification": summary | pages | {"kind": kind},
            "next_cursor": str(start + rows) if more else None,
        } | freshness

    # A page that is over the byte budget is cut to fewer rows: the cursor then names the next row.
    rows = limit
    while len(json.dumps(answer(rows)).encode()) > _ANSWER_BYTES and rows > 1:
        rows //= 2
    return _bounded(answer(rows))
