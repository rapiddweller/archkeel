# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read a bounded source excerpt and verify it against the snapshot."""

import codecs
import hashlib
import json
import os
import sqlite3
from collections.abc import Iterable
from collections.abc import Set as AbstractSet
from enum import Enum
from pathlib import Path
from typing import TypeAlias, TypedDict

from .filters import number_arg, text_arg

Row: TypeAlias = dict[str, object]
_SOURCE_LINE_BYTES = 4096
# Bound per-page cached file contents so huge generated files fall back to streaming.
_CHECKED_FILE_MAX_BYTES = 1_048_576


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
            "SELECT 1 FROM location l JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE l.ref_id=? AND sf.path=? AND l.line=? AND sf.digest IS NOT NULL",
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


# One entry holds `(line_map, total_lines)` for a verified file, or the rejection reason.
_CheckedFile: TypeAlias = tuple[dict[int, tuple[str, bool]], int] | str


def _slice_excerpt(
    name: str,
    start: int,
    anchor: int,
    count: int,
    cached_lines: dict[int, tuple[str, bool]],
    total_lines: int,
) -> _SourceExcerpt | None:
    stop = min(start + count, total_lines + 1)
    lines: list[str] = []
    truncated_lines: list[int] = []
    for line in range(start, stop):
        entry = cached_lines.get(line)
        if entry is None:
            return None
        text, cut = entry
        lines.append(text)
        if cut:
            truncated_lines.append(line)
    return {
        "path": name,
        "start": start,
        "line": anchor,
        "lines": lines,
        "truncated_lines": truncated_lines,
    }


def _batch_locations(
    db: sqlite3.Connection,
    references: Iterable[str],
    *,
    include_code: bool = False,
) -> dict[str, tuple[str, int, str | None]]:
    """Batch-load `(path, line, digest)` by `ref_id` preserving `main` before `code` precedence."""
    unique = list(dict.fromkeys(references))
    if not unique:
        return {}
    found: dict[str, tuple[str, int, str | None]] = {}
    # Bind chunks of 450 because `include_code=True` passes each chunk twice (<= 900 parameters).
    for start in range(0, len(unique), 450):
        chunk = unique[start : start + 450]
        marks = ",".join("?" * len(chunk))
        sql = (
            "SELECT l.ref_id, sf.path, l.line, sf.digest, 0 AS src "
            "FROM main.location l JOIN main.source_file sf ON sf.file_id=l.file_id "
            f"WHERE l.ref_id IN ({marks})"
        )
        params: list[str] = list(chunk)
        if include_code:
            sql += (
                " UNION ALL SELECT l.ref_id, sf.path, l.line, sf.digest, 1 AS src "
                "FROM code.location l JOIN code.source_file sf ON sf.file_id=l.file_id "
                f"WHERE l.ref_id IN ({marks})"
            )
            params.extend(chunk)
        for ref_id, path, line, digest, _ in db.execute(f"{sql} ORDER BY src", params):
            key = str(ref_id)
            if key not in found:
                found[key] = (str(path), int(line), None if digest is None else str(digest))
    return found


def source_excerpt(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    *,
    include_code: bool = False,
    checked_files: dict[tuple[str, str], _CheckedFile] | None = None,
    cache_lines: AbstractSet[int] | None = None,
    location_cache: dict[str, tuple[str, int, str | None] | None] | None = None,
    batch_refs: Iterable[str] | None = None,
) -> _SourceExcerpt:
    """Read the bounded excerpt for a snapshot reference.

    When `checked_files` is supplied for one page batch, each `(path, digest)` file up to
    `_CHECKED_FILE_MAX_BYTES` is opened and SHA-256 verified at most once within that batch.
    When `cache_lines` is also given, only those line numbers are decoded and retained.
    """
    reference = text_arg(args, "reference")
    if location_cache is not None:
        if not location_cache and batch_refs is not None:
            found = _batch_locations(db, batch_refs, include_code=include_code)
            for ref in batch_refs:
                location_cache[ref] = found.get(ref)
        row: tuple[str, int, str | None] | None = location_cache.get(reference)
    else:
        sql = (
            "SELECT sf.path, l.line, sf.digest FROM main.location l "
            "JOIN main.source_file sf ON sf.file_id=l.file_id WHERE l.ref_id=?1"
        )
        if include_code:
            sql += (
                " UNION ALL SELECT sf.path, l.line, sf.digest FROM code.location l "
                "JOIN code.source_file sf ON sf.file_id=l.file_id WHERE l.ref_id=?1"
            )
        row = db.execute(sql, (reference,)).fetchone()
    if row is None:
        raise ValueError("unknown source reference")
    name, anchor, digest = row
    start = number_arg(args, "start", max(1, anchor - 3), 2**31 - 1)
    count = number_arg(args, "limit", 24, 120)
    if not digest:
        raise ValueError("source unavailable at scan time")
    cache_key = (name, digest)
    if checked_files is not None and cache_key in checked_files:
        cached = checked_files[cache_key]
        if isinstance(cached, str):
            raise ValueError(cached)
        hit = _slice_excerpt(name, start, anchor, count, cached[0], cached[1])
        if hit is not None:
            return hit
    try:
        resolved = source_path(root, name)
    except ValueError as error:
        if checked_files is not None:
            checked_files[cache_key] = str(error)
        raise
    hasher = hashlib.sha256()
    lines: list[str] = []
    truncated_lines: list[int] = []
    kept: dict[int, tuple[str, bool]] = {}
    total_lines = 0
    index = 1
    fragment = bytearray()
    line_bytes = 0
    previous_ends_cr = False
    with resolved.open("rb") as stream:
        cache_this = (
            checked_files is not None
            and os.fstat(stream.fileno()).st_size <= _CHECKED_FILE_MAX_BYTES
        )
        while True:
            chunk = stream.readline(65536)
            hasher.update(chunk)
            ended = chunk.endswith(b"\n")
            in_range = start <= index < start + count
            keep_line = cache_this and (cache_lines is None or index in cache_lines)
            if in_range or keep_line:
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
                    text = codecs.utf_8_decode(fragment[:size], "replace", not cut)[0]
                    if in_range:
                        if cut:
                            truncated_lines.append(index)
                        lines.append(text)
                    if keep_line:
                        kept[index] = (text, cut)
                    total_lines = index
                    fragment.clear()
                    line_bytes = 0
                previous_ends_cr = chunk.endswith(b"\r")
            elif ended or chunk:
                total_lines = index
            if not chunk:
                break
            if ended:
                index += 1
    if hasher.hexdigest() != digest:
        if checked_files is not None:
            checked_files[cache_key] = "source changed since scan"
        raise ValueError("source changed since scan")
    if cache_this and checked_files is not None:
        checked_files[cache_key] = (kept, total_lines)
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


def relation_evidence_items(db: sqlite3.Connection, rel_ids: list[str]) -> dict[str, list[Row]]:
    """Read ordered `relation_evidence` rows with coordinates and `EVD-*` ids in batches."""
    out: dict[str, list[Row]] = {}
    for start in range(0, len(rel_ids), 900):
        chunk = rel_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for rid, p, line, el, col, ref, role, epart, eid in db.execute(
            "SELECT re.relation_id, sf.path, l.line, l.end_line, l.col, l.ref_id, "
            "re.role, re.part, re.evidence_id "
            "FROM relation_evidence re "
            "JOIN location l ON l.loc_id=re.loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            f"WHERE re.relation_id IN ({marks}) ORDER BY re.relation_id, re.seq",
            chunk,
        ):
            site: Row = {"path": p, "line": line, "reference": ref}
            if el is not None:
                site["end_line"] = el
            if col is not None:
                site["column"] = col
            if role is not None:
                site["role"] = role
            if epart is not None:
                site["part"] = epart
            if eid is not None:
                site["evidence_id"] = eid
            out.setdefault(str(rid), []).append(site)
    return out


def relation_evidence(db: sqlite3.Connection, args: Row) -> Row:
    """Read one page of evidence for the selected relation."""
    rel_id = text_arg(args, "relation")
    row = db.execute(
        "SELECT id, source, target, kind, part, resolution, fact_id, edge_id, count, "
        "evidence_count, origin_incomplete, source_name, target_name, body "
        "FROM relation WHERE id=?",
        (rel_id,),
    ).fetchone()
    if not row:
        raise ValueError("unknown relation")
    (rid, src, tgt, kind, part, res, fid, eid, cnt, ev_cnt, incomp, sname, tname, raw) = row
    body: Row = json.loads(raw)
    body.update(id=rid, source=src, target=tgt, kind=kind, resolution=res)
    if part is not None or kind in ("call", "source_call", "import_site", "inferred_receiver"):
        body["part"] = part
    if kind == "import" and cnt is not None:
        body.setdefault("count", cnt)
    for col, key in (
        (fid, "fact_id"),
        (eid, "edge_id"),
        (sname, "source_name"),
        (tname, "target_name"),
    ):
        if col is not None:
            body[key] = col
    if kind == "call" and "connector" not in body:
        body.setdefault("target_definition_id", None)
        body.setdefault("reason", None)
    elif kind in ("import_site", "inferred_receiver"):
        for k in ("reason", "specifier", "symbol", "target_file"):
            body.setdefault(k, None)
    if incomp:
        body["origin_evidence_incomplete"] = True
    items = relation_evidence_items(db, [str(rid)]).get(str(rid), [])
    if (
        "origin_facts" not in body
        and "origin_facts_complete" not in body
        and kind == "import"
        and body.get("facts")
    ):
        matched_ids = [
            str(r[0])
            for r in db.execute(
                "SELECT relation.id FROM relation JOIN json_each(?) fact "
                "ON relation.fact_id=json_extract(fact.value,'$.id') "
                "AND relation.part IS json_extract(fact.value,'$.part') "
                "WHERE relation.kind='import_site' AND relation.resolution='local' "
                "AND json_extract(relation.body,'$.evidence_class')='FACT'",
                (json.dumps(body["facts"]),),
            )
        ]
        known = {str(item["reference"]): item for item in items}
        for site_list in relation_evidence_items(db, matched_ids).values():
            for item in site_list:
                known.setdefault(str(item["reference"]), item)
        items = sorted(known.values(), key=lambda item: (str(item["path"]), int(str(item["line"]))))
    cursor = text_arg(args, "cursor", "")
    if cursor and not (cursor.isascii() and cursor.isdecimal()):
        raise ValueError("invalid evidence cursor")
    offset = int(cursor or "0")
    limit = number_arg(args, "limit", 200, 200)
    total = len(items)
    published_total = body.get("evidence_total")
    evidence_total = max(
        total,
        int(ev_cnt) if ev_cnt is not None else total,
        published_total if type(published_total) is int else total,
    )
    page = items[offset : offset + limit]
    return {
        "items": page,
        "relation": dict(body, evidence=page),
        "total": total,
        "evidence_total": evidence_total,
        "evidence_truncated": evidence_total > total or bool(incomp),
        "next_cursor": str(offset + limit) if offset + limit < total else None,
    }
