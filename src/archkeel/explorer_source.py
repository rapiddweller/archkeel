# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read a bounded source excerpt and verify it against the snapshot."""

import codecs
import hashlib
import json
import sqlite3
from enum import Enum
from pathlib import Path
from typing import TypedDict

Row = dict[str, object]
_SOURCE_LINE_BYTES = 4096


class _SourceExcerpt(TypedDict):
    path: str
    start: int
    line: int
    lines: list[str]
    truncated_lines: list[int]


def location_reference(path: str, line: int) -> str:
    """Return the snapshot key for a source location."""
    return hashlib.sha256(json.dumps([path, line]).encode()).hexdigest()


def indexed_location_reference(db: sqlite3.Connection, path: str, line: int) -> str | None:
    """Link only locations with source captured by this snapshot."""
    key = location_reference(path, line)
    return (
        key
        if db.execute(
            "SELECT 1 FROM location WHERE id=? AND path=? AND line=? AND digest IS NOT NULL",
            (key, path, line),
        ).fetchone()
        is not None
        else None
    )


def _source_path(root: Path, name: str) -> Path:
    relative = Path(name)
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError("source outside scan root")
    path = root / relative
    if path.resolve() != root.resolve() / relative or not path.is_file():
        raise ValueError("source unavailable")
    return path


def _number(args: Row, name: str, default: int, maximum: int) -> int:
    value = args.get(name, default)
    if isinstance(value, str) and value.isascii() and value.isdecimal() and len(value) <= 10:
        value = int(value)
    if type(value) is not int or not 1 <= value <= maximum:
        raise ValueError(f"invalid {name}: expected 1..{maximum}")
    return value


def _source(db: sqlite3.Connection, root: Path, args: Row) -> _SourceExcerpt:
    row = db.execute(
        "SELECT path,line,digest FROM location WHERE id=?", (_text(args, "reference"),)
    ).fetchone()
    if row is None:
        raise ValueError("unknown source reference")
    name, anchor, digest = row
    start = _number(args, "start", max(1, anchor - 3), 2**31 - 1)
    count = _number(args, "limit", 24, 120)
    if not digest:
        raise ValueError("source unavailable at scan time")
    hasher = hashlib.sha256()
    lines: list[str] = []
    truncated_lines: list[int] = []
    index = 1
    fragment = bytearray()
    line_bytes = 0
    previous_ends_cr = False
    with _source_path(root, name).open("rb") as stream:
        while True:
            chunk = stream.readline(65536)
            hasher.update(chunk)
            ended = chunk.endswith(b"\n")
            if start <= index < start + count:
                fragment.extend(chunk[: _SOURCE_LINE_BYTES - len(fragment)])
                line_bytes += len(chunk)
                if line_bytes and (ended or not chunk):
                    size = line_bytes
                    if ended:
                        size -= 1
                        # A full read can end between CR and LF.
                        if chunk.endswith(b"\r\n") or (chunk == b"\n" and previous_ends_cr):
                            size -= 1
                    cut = size > _SOURCE_LINE_BYTES
                    if cut:
                        truncated_lines.append(index)
                    lines.append(codecs.utf_8_decode(fragment[:size], "replace", not cut)[0])
                    fragment.clear()
                    line_bytes = 0
                previous_ends_cr = chunk.endswith(b"\r")
            if not chunk:
                break
            if ended:
                index += 1
    if hasher.hexdigest() != digest:
        raise ValueError("source changed since scan")
    return {
        "path": name,
        "start": start,
        "line": anchor,
        "lines": lines,
        "truncated_lines": truncated_lines,
    }


class _Direction(Enum):
    BOTH = "both"
    INBOUND = "in"
    OUTBOUND = "out"


def _text(args: Row, name: str, default: str | None = None) -> str:
    value = args.get(name, default)
    if not isinstance(value, str) or len(value) > 4096:
        raise ValueError(f"invalid {name}")
    return value


def _relation_evidence(db: sqlite3.Connection, args: Row) -> Row:
    row = db.execute("SELECT body FROM relation WHERE id=?", (_text(args, "relation"),)).fetchone()
    if not row:
        raise ValueError("unknown relation")
    body = json.loads(row[0])
    items = body["evidence"]
    if (
        "origin_facts" not in body
        and "origin_facts_complete" not in body
        and body["kind"] == "import"
    ):
        rows = db.execute(
            "SELECT relation.body FROM relation JOIN json_each(?) fact "
            "ON json_extract(relation.body,'$.fact_id')=json_extract(fact.value,'$.id') "
            "AND json_extract(relation.body,'$.part') IS json_extract(fact.value,'$.part') "
            "WHERE relation.kind='import_site' "
            "AND json_extract(relation.body,'$.resolution')='local' "
            "AND json_extract(relation.body,'$.evidence_class')='FACT'",
            (json.dumps(body.get("facts", [])),),
        )
        known = {item["reference"]: item for item in items}
        for row in rows:
            for item in json.loads(row[0])["evidence"]:
                known.setdefault(item["reference"], item)
        items = sorted(known.values(), key=lambda item: (item["path"], item["line"]))
    cursor = _text(args, "cursor", "")
    if cursor and not (cursor.isascii() and cursor.isdecimal()):
        raise ValueError("invalid evidence cursor")
    offset = int(cursor or "0")
    limit = _number(args, "limit", 200, 200)
    total = len(items)
    evidence_total = max(total, body.get("evidence_total", total))
    return {
        "items": items[offset : offset + limit],
        "relation": dict(body, evidence=items[offset : offset + limit]),
        "total": total,
        "evidence_total": evidence_total,
        "evidence_truncated": evidence_total > total
        or body.get("origin_evidence_incomplete", False),
        "next_cursor": str(offset + limit) if offset + limit < total else None,
    }
