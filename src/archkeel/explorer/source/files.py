# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project file coverage and search the texts of a live Base + Code store."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
import time
from collections import Counter
from collections.abc import Iterable
from fnmatch import fnmatchcase
from pathlib import Path, PureWindowsPath
from typing import Protocol

from ..records.filters import number_arg, text_arg
from ..records.locations import Row, source_path
from ..verification.finding import is_sha256_text
from .call_evidence import ALL_ELEMENTS_CTE
from .impact_git import open_regular

_SEARCH_BYTES = 4 << 20
_MAX_HITS = 10_000
_MISSING = "missing"
_UNSAFE_CHARS = frozenset("\0\\")


class _Hit(Protocol):
    def start(self) -> int: ...

    def end(self) -> int: ...


def _paths(names: list[str]) -> set[str]:
    for name in names:
        if (
            not name
            or len(name) > 4096
            or not _UNSAFE_CHARS.isdisjoint(name)
            or PureWindowsPath(name).anchor
            or os.pardir in name.split("/")
        ):
            raise ValueError("invalid project path")
    return {Path(name).as_posix() for name in names}


def check_index_coverage(
    db: sqlite3.Connection, root: Path, paths: list[str], scopes: list[str]
) -> Row:
    """Show file observations from `code.code_file` and `code.code_file_gap`."""
    wanted = _paths(paths)
    prefixes = tuple("" if p == os.curdir else p + "/" for p in _paths(scopes))
    items: list[Row] = []
    cursor = db.execute(
        "SELECT path, part, language, digest, status, reason, "
        "source_state AS source, source_calls_state AS source_calls, "
        "definitions, tests, imports, calls, unlinked_calls "
        "FROM code.code_file ORDER BY path, part"
    )
    keys = [field[0] for field in cursor.description]
    missing = wanted.copy()
    by_file = db.execute(
        "SELECT path, part, body FROM code.code_file_gap "
        "WHERE path IS NOT NULL ORDER BY path, part, seq"
    )
    gap = next(by_file, None)
    for values in cursor:
        path, part = values[:2]
        key = (path, part or "")
        while gap and (gap[0], gap[1] or "") < key:
            gap = next(by_file, None)
        if (wanted or prefixes) and path not in wanted and not path.startswith(prefixes):
            continue
        missing.discard(path)
        row: Row = dict(zip(keys, values, strict=True))
        row["freshness"] = "snapshot" if row["digest"] else "unknown"
        details: list[Row] = []
        size = 0
        count = 0
        while gap and gap[0] == path and gap[1] == part:
            body = gap[2]
            gap = next(by_file, None)
            count += 1
            if size + len(body) <= 4096:
                details.append(json.loads(body))
                size += len(body)
        items.append(
            row | {"gaps": details, "gap_count": count, "gaps_truncated": count > len(details)}
        )
    for path in missing:
        target = root / path
        status = "excluded"
        if (
            target.parent.resolve() == target.parent
            and not target.is_symlink()
            and not target.exists()
        ):
            status = _MISSING
        items.append(
            {"path": path, "status": status, "reason": "outside_inventory", "freshness": "unknown"}
        )
    if missing:
        items.sort(key=lambda i: str(i["path"]))
    unattributed = db.execute(
        "SELECT count(*) FROM code.code_file_gap WHERE path IS NULL"
    ).fetchone()[0]
    answer: Row = {"items": items, "unlocated_gaps": unattributed, "truncated": False}
    if unattributed:
        answer |= _matching_project_gaps(db, items, wanted, prefixes)
    return answer


_GAP_LIST_BYTES = 2048
_GAP_REASON_CHARS = 300


def gap_reason_fields(reason: str) -> Row:
    """Bound a project-gap reason with machine-readable truncation metadata (AD-3023)."""
    truncated = len(reason) > _GAP_REASON_CHARS
    text = reason[:_GAP_REASON_CHARS] if truncated else reason
    return {"reason": text, "reason_truncated": truncated}


def fit_gap_rows(items: Iterable[Row]) -> list[Row]:
    """Return as many gap rows as fit inside `_GAP_LIST_BYTES` of JSON text."""
    shown: list[Row] = []
    remaining = _GAP_LIST_BYTES
    for entry in items:
        size = len(json.dumps(entry)) + 2
        if size <= remaining:
            shown.append(entry)
            remaining -= size
        if remaining <= 0:
            break
    return shown


def _matching_project_gaps(
    db: sqlite3.Connection, items: list[Row], wanted: set[str], prefixes: tuple[str, ...]
) -> Row:
    rows = db.execute(
        "SELECT json_extract(body,'$.id'), part, kind, reason, json_extract(body,'$.subjects') "
        "FROM code.code_file_gap WHERE kind = 'project_gap' ORDER BY seq"
    ).fetchall()
    parts = {item.get("part") for item in items if item.get("part") is not None}
    scoped = bool(wanted or prefixes) and "" not in prefixes
    targets = (*wanted, *prefixes)
    matched: list[Row] = []
    for key, part, kind, reason, raw_subjects in rows:
        subjects = json.loads(raw_subjects) if raw_subjects else []
        if scoped and part not in parts and not _subject_covers(subjects, targets):
            continue
        matched.append({"id": key, "part": part, "kind": kind, **gap_reason_fields(reason)})
    if not matched:
        return {}
    shown = fit_gap_rows(matched)
    return {
        "project_gaps": shown,
        "project_gaps_total": len(matched),
        "project_gaps_truncated": len(shown) < len(matched),
    }


def _subject_covers(subjects: object, targets: tuple[str, ...]) -> bool:
    if not isinstance(subjects, list):
        return False
    for subject in subjects:
        if not isinstance(subject, str):
            continue
        parent = Path(subject).parent.as_posix()
        prefix = "" if parent == os.curdir else parent + "/"
        if any(
            t == subject
            or t == parent
            or t.startswith(prefix)
            or (t.endswith("/") and subject.startswith(t))
            for t in targets
        ):
            return True
    return False


def _symbols(db: sqlite3.Connection, items: list[Row]) -> None:
    """Attach the innermost declaration range for each search hit from Base + Code."""
    names = {text_arg(item, "path") for item in items}
    if not names:
        return
    rows = db.execute(
        f"WITH {ALL_ELEMENTS_CTE} "
        "SELECT loc_path AS path, loc_line AS first, "
        "coalesce(body_end_line,json_extract(body,'$.declaration_evidence[0].end_line'),"
        "loc_end_line) AS last, "
        "coalesce(json_extract(body,'$.declaration_evidence[0].column'),loc_col,1) AS col,id,name "
        "FROM all_el WHERE loc_path IN (SELECT value FROM json_each(?)) "
        "AND loc_line IS NOT NULL AND last IS NOT NULL "
        "ORDER BY loc_path, first, col, last DESC, id",
        (json.dumps(sorted(names)),),
    )
    active: list[sqlite3.Row] = []
    row = next(rows, None)
    for item in items:
        path = text_arg(item, "path")
        line = number_arg(item, "line", 1, 2**31 - 1)
        column = number_arg(item, "column", 1, 2**31 - 1)
        while row and (row[0], row[1], row[3]) <= (path, line, column):
            active.append(row)
            row = next(rows, None)
        while active and (active[-1][0] != path or active[-1][2] < line):
            active.pop()
        if active and (len(active) == 1 or active[-2][:4] != active[-1][:4]):
            item["symbol"] = {"id": active[-1][4], "name": active[-1][5]}


def read_snapshot_bytes(
    root: Path, path: str, digest: str | None, limit: int = _SEARCH_BYTES
) -> bytes | None:
    """Read an admitted regular file verified against its recorded SHA-256 digest.

    None for a file without a digest or with more than `limit` bytes.
    """
    if not is_sha256_text(digest):
        return None
    file = source_path(root, path)
    info = file.lstat()
    limit = min(limit, _SEARCH_BYTES)
    if info.st_size > limit:
        return None
    with open_regular(file, info) as stream:
        data = stream.read(limit + 1)
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("source changed since scan")
    return data


def search_code(
    db: sqlite3.Connection,
    root: Path,
    pattern: str,
    regex: bool,
    paths: list[str],
    file_pattern: str,
    case_sensitive: bool,
    context: int,
) -> Row:
    """Search admitted UTF-8 files, including unparsed files. Never return stale text."""
    import regex as engine

    if not pattern or len(pattern) > 1024 or len(file_pattern) > 1024 or not 0 <= context <= 5:
        raise ValueError("invalid text pattern or context")
    try:
        expr = engine.compile(
            pattern if regex else engine.escape(pattern),
            engine.VERSION1 | (0 if case_sensitive else engine.IGNORECASE),
        )
    except (engine.error, OverflowError, RecursionError) as error:
        raise ValueError("invalid regular expression") from error
    wanted = _paths(paths)
    prefixes = tuple("" if p == os.curdir else p + "/" for p in wanted)
    items: list[Row] = []
    skipped: Counter[str] = Counter()
    omitted: list[dict[str, str]] = []
    remaining = 2048

    def omit(path: str, reason: str) -> None:
        nonlocal remaining
        skipped[reason] += 1
        entry = {"path": path, "reason": reason}
        remaining -= len(json.dumps(entry)) + 2
        if remaining >= 0:
            omitted.append(entry)

    searched = 0
    truncated = False
    hit: _Hit
    deadline = time.monotonic() + 10
    for path, digest, status in db.execute(
        "SELECT path, digest, CASE WHEN min(status)=max(status) THEN min(status) ELSE 'mixed' END "
        "FROM code.code_file GROUP BY path, digest ORDER BY path"
    ):
        if time.monotonic() > deadline:
            raise ValueError("text search exceeded its time budget")
        if (wanted and path not in wanted and not path.startswith(prefixes)) or (
            file_pattern and not fnmatchcase(path, file_pattern)
        ):
            continue
        if not digest:
            omit(path, "no_snapshot_digest")
            continue
        data = read_snapshot_bytes(root, path, digest)
        if data is None:
            omit(path, "size_limit")
            continue
        if 0 in data:
            omit(path, "binary")
            continue
        try:
            lines = data.decode("utf-8").removesuffix("\n").split("\n") if data else []
        except UnicodeDecodeError:
            omit(path, "invalid_utf8")
            continue
        searched += 1
        for index, line in enumerate(lines):
            if case_sensitive and not regex and pattern not in line:
                continue
            text = line.removesuffix("\r")
            left = deadline - time.monotonic()
            if left <= 0:
                raise ValueError("text search exceeded its time budget")
            try:
                for hit in expr.finditer(text, timeout=min(0.1, left)):
                    if len(items) >= _MAX_HITS:
                        truncated = True
                        break
                    start = max(0, hit.start() - 160)
                    row: Row = {
                        "path": path,
                        "index_status": status,
                        "line": index + 1,
                        "column": hit.start() + 1,
                        "end_column": hit.end() + 1,
                        "text": text[start : start + 320],
                        "text_column": start + 1,
                        "text_truncated": len(text) > 320,
                    }
                    if context:
                        window = lines[max(0, index - context) : index + context + 1]
                        row["context"] = [s.removesuffix("\r")[:48] for s in window]
                        row["context_truncated"] = any(
                            len(s.removesuffix("\r")) > 48 for s in window
                        )
                    items.append(row)
            except TimeoutError as error:
                raise ValueError("regular expression exceeded its time budget") from error
            if truncated:
                break
        if truncated:
            break
    _symbols(db, items)
    return {
        "items": items,
        "truncated": truncated,
        "skipped": dict(skipped),
        "omitted": omitted,
        "omissions_truncated": sum(skipped.values()) > len(omitted),
        "searched_files": searched,
    }
