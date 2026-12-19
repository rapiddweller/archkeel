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
from typing import TypeAlias, TypedDict

from .filters import number_arg, text_arg
from .slim import is_slim_db, slim_relation_evidence_items

Row: TypeAlias = dict[str, object]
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
    if is_slim_db(db):
        found = db.execute(
            "SELECT 1 FROM location l JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE l.ref_id=? AND sf.path=? AND l.line=? AND sf.digest IS NOT NULL",
            (key, path, line),
        ).fetchone()
        return key if found is not None else None
    return (
        key
        if db.execute(
            "SELECT 1 FROM location WHERE id=? AND path=? AND line=? AND digest IS NOT NULL",
            (key, path, line),
        ).fetchone()
        is not None
        else None
    )


def source_path(root: Path, name: str) -> Path:
    """Resolve a source path within the project root."""
    relative = Path(name)
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError("source outside scan root")
    path = root / relative
    if path.resolve() != root.resolve() / relative or not path.is_file():
        raise ValueError("source unavailable")
    return path


def source_excerpt(db: sqlite3.Connection, root: Path, args: Row) -> _SourceExcerpt:
    """Read the bounded excerpt for a snapshot reference."""
    ref = text_arg(args, "reference")
    if is_slim_db(db):
        row = db.execute(
            "SELECT sf.path, l.line, sf.digest FROM location l "
            "JOIN source_file sf ON sf.file_id=l.file_id WHERE l.ref_id=?",
            (ref,),
        ).fetchone()
    else:
        row = db.execute("SELECT path,line,digest FROM location WHERE id=?", (ref,)).fetchone()
    if row is None:
        raise ValueError("unknown source reference")
    name, anchor, digest = row
    start = number_arg(args, "start", max(1, anchor - 3), 2**31 - 1)
    count = number_arg(args, "limit", 24, 120)
    if not digest:
        raise ValueError("source unavailable at scan time")
    hasher = hashlib.sha256()
    lines: list[str] = []
    truncated_lines: list[int] = []
    index = 1
    fragment = bytearray()
    line_bytes = 0
    previous_ends_cr = False
    with source_path(root, name).open("rb") as stream:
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


class Direction(Enum):
    """Select the incoming, outgoing or combined relation sites."""

    BOTH = "both"
    INBOUND = "in"
    OUTBOUND = "out"


def _hydrate_slim_relation(db: sqlite3.Connection, row: tuple[object, ...]) -> Row:
    (rid, src, tgt, kind, part, res, fid, eid, cnt, ev_cnt, incomp, sname, tname, raw_body) = row
    body: Row = json.loads(str(raw_body))
    body.update(
        id=rid,
        source=src,
        target=tgt,
        kind=kind,
        resolution=res,
        count=cnt,
        evidence_count=ev_cnt,
        evidence=slim_relation_evidence_items(db, str(rid)),
    )
    if part is not None:
        body["part"] = part
    if fid is not None:
        body["fact_id"] = fid
    if eid is not None:
        body["edge_id"] = eid
    if incomp:
        body["origin_evidence_incomplete"] = True
    if sname is not None:
        body["source_name"] = sname
    if tname is not None:
        body["target_name"] = tname
    return body


def relation_evidence(db: sqlite3.Connection, args: Row) -> Row:
    """Read one page of evidence for the selected relation."""
    slim = is_slim_db(db)
    rel_id = text_arg(args, "relation")
    if slim:
        row = db.execute(
            "SELECT id, source, target, kind, part, resolution, fact_id, edge_id, "
            "count, evidence_count, origin_incomplete, source_name, target_name, body "
            "FROM relation WHERE id=?",
            (rel_id,),
        ).fetchone()
        if not row:
            raise ValueError("unknown relation")
        body = _hydrate_slim_relation(db, row)
        raw_ev = body.get("evidence")
        items: list[Row] = list(raw_ev) if isinstance(raw_ev, list) else []
    else:
        row = db.execute("SELECT body FROM relation WHERE id=?", (rel_id,)).fetchone()
        if not row:
            raise ValueError("unknown relation")
        body = json.loads(row[0])
        raw_ev = body["evidence"]
        items = list(raw_ev) if isinstance(raw_ev, list) else []
    if (
        "origin_facts" not in body
        and "origin_facts_complete" not in body
        and body["kind"] == "import"
    ):
        if slim:
            site_rows = db.execute(
                "SELECT r.id FROM relation r JOIN json_each(?) fact "
                "ON r.fact_id=json_extract(fact.value,'$.id') "
                "AND r.part IS json_extract(fact.value,'$.part') "
                "WHERE r.kind='import_site' AND r.resolution='local' "
                "AND json_extract(r.body,'$.evidence_class')='FACT'",
                (json.dumps(body.get("facts", [])),),
            ).fetchall()
            known = {item["reference"]: item for item in items}
            for (site_id,) in site_rows:
                for item in slim_relation_evidence_items(db, str(site_id)):
                    known.setdefault(item["reference"], item)
        else:
            ev_cursor = db.execute(
                "SELECT relation.body FROM relation JOIN json_each(?) fact "
                "ON json_extract(relation.body,'$.fact_id')=json_extract(fact.value,'$.id') "
                "AND json_extract(relation.body,'$.part') IS json_extract(fact.value,'$.part') "
                "WHERE relation.kind='import_site' "
                "AND json_extract(relation.body,'$.resolution')='local' "
                "AND json_extract(relation.body,'$.evidence_class')='FACT'",
                (json.dumps(body.get("facts", [])),),
            )
            known = {item["reference"]: item for item in items}
            for row in ev_cursor:
                for item in json.loads(row[0])["evidence"]:
                    known.setdefault(item["reference"], item)
        items = sorted(known.values(), key=lambda item: (item["path"], item["line"]))
    cursor = text_arg(args, "cursor", "")
    if cursor and not (cursor.isascii() and cursor.isdecimal()):
        raise ValueError("invalid evidence cursor")
    offset = int(cursor or "0")
    limit = number_arg(args, "limit", 200, 200)
    total = len(items)
    raw_total = body.get("evidence_total", total)
    evidence_total = max(total, raw_total if isinstance(raw_total, int) else total)
    return {
        "items": items[offset : offset + limit],
        "relation": dict(body, evidence=items[offset : offset + limit]),
        "total": total,
        "evidence_total": evidence_total,
        "evidence_truncated": evidence_total > total
        or body.get("origin_evidence_incomplete", False),
        "next_cursor": str(offset + limit) if offset + limit < total else None,
    }
