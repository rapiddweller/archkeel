# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project file coverage and search the texts of a live code snapshot."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
import time
from collections import Counter
from collections.abc import Mapping
from fnmatch import fnmatchcase
from pathlib import Path, PureWindowsPath
from threading import Lock

from ..records.filters import number_arg, text_arg
from ..records.locations import Row, source_path
from ..records.rows import COMPLETE, record_object, row_iter, strings
from ..snapshot.core_explorer_identity import Stamp, settled, stamp
from ..verification.finding import is_sha256_text
from .call_paths import CANDIDATE, RESOLVED
from .impact_git import open_regular

# Limit transient text and result memory independently of the snapshot's total input size.
_SEARCH_BYTES = 4 << 20
# Bytes that matched their scan digest while their stamp was settled (#2652). A changed, replaced
# or renamed file has a new stamp, so it is read and checked again.
_VERIFIED: dict[Path, tuple[Stamp, str, bytes]] = {}
_VERIFIED_BYTES = 0
_VERIFIED_LOCK = Lock()
_VERIFIED_LIMIT = 128 << 20
_MAX_HITS = 10_000
_SELECTED = "selected_files"
_SOURCE_STATES = frozenset({"source", "source_calls"})
_MISSING = "missing"
_UNSUPPORTED = "unsupported"
_UNSAFE_CHARS = frozenset("\0\\")


def store_files(
    db: sqlite3.Connection, topology: Row, file_digests: Mapping[str, str] | None
) -> None:
    """Keep the original inventory and count only facts in the published code graph."""
    digests = file_digests or {}
    db.execute(
        "CREATE TABLE code_file(path TEXT,part TEXT,language TEXT,digest TEXT,status TEXT,"
        "reason TEXT,source TEXT,source_calls TEXT,definitions INTEGER,tests INTEGER,"
        "imports INTEGER,calls INTEGER,unlinked_calls INTEGER)"
    )
    db.execute("CREATE TABLE code_file_gap(path TEXT,part TEXT,body TEXT)")
    db.execute("CREATE INDEX file_gaps ON code_file_gap(path,part)")
    locations = record_object(topology.get("locations", {}))
    gapped: set[tuple[object, object]] = set()
    for gap in row_iter(topology.get("collection_gaps")):
        evidence = strings(gap, "evidence")
        for key in evidence or (None,):
            site = record_object(locations[key]) if key in locations else {}
            gapped.add((gap.get("part"), site.get("path")))
            detail = gap | site | {"evidence": key}
            db.execute(
                "INSERT INTO code_file_gap VALUES (?,?,?)",
                (site.get("path"), gap.get("part"), json.dumps(detail)),
            )
    definitions = {
        (part, path): (symbols, tests)
        for part, path, symbols, tests in db.execute(
            "SELECT json_extract(body,'$.part'),"
            "json_extract(body,'$.declaration_evidence[0].path'),"
            "count(*),count(*) FILTER(WHERE json_extract(body,'$.is_test')=1) "
            "FROM element WHERE json_type(body,'$.declaration_evidence')='array' GROUP BY 1,2"
        )
    }
    relations = {
        (part, path): (imports, calls, unlinked)
        for part, path, imports, calls, unlinked in db.execute(
            "SELECT json_extract(body,'$.part'),json_extract(body,'$.evidence[0].path'),"
            "count(*) FILTER(WHERE kind='import_site'),count(*) FILTER(WHERE kind='call'),"
            "count(*) FILTER(WHERE kind='call' AND (target IS NULL OR "
            "coalesce(json_extract(body,'$.resolution'),'') NOT IN (?,?))) "
            "FROM relation WHERE kind IN ('call','import_site') GROUP BY 1,2",
            (RESOLVED, CANDIDATE),
        )
    }
    coverage = {c.get("part"): c for c in row_iter(topology.get("coverage"))}
    remaining = set(digests)
    for inventory in row_iter(topology.get("explorer")):
        part = inventory.get("part")
        report = coverage.get(part, {})
        states = record_object(report["states"]) if report.get("states") is not None else {}
        observed = {text_arg(f, "path") for f in row_iter(inventory.get("files"))}
        selected = set(strings(report, _SELECTED)) if _SELECTED in report else set()
        for path in observed | selected:
            remaining.discard(path)
            symbols, tests = definitions.get((part, path), (0, 0))
            imports, calls, unlinked = relations.get((part, path), (0, 0, 0))
            status, reason = "indexed", None
            digest = digests.get(path)
            if digest == _MISSING:
                status, reason = _MISSING, "absent_at_scan"
            elif states.get("source") == _UNSUPPORTED:
                status, reason = _UNSUPPORTED, "unsupported_source"
            elif path not in observed:
                status, reason = "unknown", "no_file_observation"
            elif not is_sha256_text(digest):
                status, reason = "unknown", "no_snapshot_digest"
            elif (part, path) in gapped:
                status, reason = "partial", "collection_gap"
            elif unlinked:
                status, reason = "partial", "unlinked_calls"
            elif any(inventory.get(k) is None for k in ("symbols", "imports", "calls")):
                status, reason = "unknown", "incomplete_inventory"
            elif not _SOURCE_STATES.issubset(states):
                status, reason = "unknown", "missing_part_coverage"
            elif any(states[k] != COMPLETE for k in _SOURCE_STATES):
                status, reason = "partial", "part_coverage_incomplete"
            db.execute(
                "INSERT INTO code_file VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (
                    path,
                    part,
                    inventory.get("language"),
                    digest if is_sha256_text(digest) else None,
                    status,
                    reason,
                    states.get("source"),
                    states.get("source_calls"),
                    symbols if inventory.get("symbols") is not None else None,
                    tests if inventory.get("symbols") is not None else None,
                    imports if inventory.get("imports") is not None else None,
                    calls if inventory.get("calls") is not None else None,
                    unlinked if inventory.get("calls") is not None else None,
                ),
            )
    selection_known = bool(coverage) and all(_SELECTED in c for c in coverage.values())
    for path in remaining:
        digest = digests[path]
        if digest == _MISSING:
            status, reason = _MISSING, "absent_at_scan"
        elif not is_sha256_text(digest):
            status, reason = "excluded", "not_regular"
        elif selection_known:
            status, reason = "excluded", "not_selected"
        else:
            status, reason = "unknown", "no_file_observation"
        db.execute(
            "INSERT INTO code_file(path,digest,status,reason) VALUES (?,?,?,?)",
            (path, digest if is_sha256_text(digest) else None, status, reason),
        )
    db.execute("CREATE INDEX code_files_by_path ON code_file(path,part)")
    # Covering partial index for code_search without scanning all JSON element bodies.
    db.execute(
        "CREATE INDEX element_decl ON element("
        "json_extract(body,'$.declaration_evidence[0].path'),"
        "json_extract(body,'$.declaration_evidence[0].line'),id,lower(name),"
        "json_extract(body,'$.is_test')) "
        "WHERE json_type(body,'$.declaration_evidence')='array'"
    )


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
    """Show file observations and preserve unresolved evidence even for empty modules."""
    wanted = _paths(paths)
    prefixes = tuple("" if p == os.curdir else p + "/" for p in _paths(scopes))
    items: list[Row] = []
    cursor = db.execute("SELECT * FROM code_file ORDER BY path,part")
    keys = [field[0] for field in cursor.description]
    missing = wanted.copy()
    by_file = db.execute(
        "SELECT path,part,body FROM code_file_gap WHERE path IS NOT NULL ORDER BY path,part,rowid"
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
    unattributed = db.execute("SELECT count(*) FROM code_file_gap WHERE path IS NULL").fetchone()[0]
    return {"items": items, "unlocated_gaps": unattributed, "truncated": False}


def _symbols(db: sqlite3.Connection, items: list[Row]) -> None:
    # Query declaration ranges once, only for files with hits. Prefer the innermost scope.
    names = {text_arg(item, "path") for item in items}
    if not names:
        return
    rows = db.execute(
        "SELECT json_extract(body,'$.declaration_evidence[0].path') AS path,"
        "json_extract(body,'$.declaration_evidence[0].line') AS first,"
        "coalesce(json_extract(body,'$.body_end_line'),"
        "json_extract(body,'$.declaration_evidence[0].end_line')) AS last,"
        "coalesce(json_extract(body,'$.declaration_evidence[0].column'),1) AS col,"
        "id,name FROM element WHERE path IN (SELECT value FROM json_each(?)) "
        "AND first IS NOT NULL AND last IS NOT NULL ORDER BY path,first,col,last DESC,id",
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


def read_snapshot_bytes(root: Path, path: str, digest: str | None) -> bytes | None:
    """Read an admitted regular file. Missing receipts and oversized inputs prove no content."""
    if not is_sha256_text(digest):
        return None
    file = source_path(root, path)
    info = file.lstat()
    if info.st_size > _SEARCH_BYTES:
        return None
    mark = stamp(info)
    with _VERIFIED_LOCK:
        hit = _VERIFIED.get(file)
    if hit and hit[0] == mark and hit[1] == digest:
        return hit[2]
    with open_regular(file, info) as stream:
        data = stream.read(_SEARCH_BYTES + 1)
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("source changed since scan")
    if settled(info):
        _remember(file, (mark, digest, data))
    return data


def _remember(file: Path, entry: tuple[Stamp, str, bytes]) -> None:
    """Keep verified bytes for the next search of this session, within a fixed memory budget."""
    global _VERIFIED_BYTES
    with _VERIFIED_LOCK:
        if _VERIFIED_BYTES + len(entry[2]) > _VERIFIED_LIMIT:
            _VERIFIED.clear()
            _VERIFIED_BYTES = 0
        old = _VERIFIED.get(file)
        _VERIFIED_BYTES += len(entry[2]) - (len(old[2]) if old else 0)
        _VERIFIED[file] = entry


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
    deadline = time.monotonic() + 10
    for path, digest, status in db.execute(
        "SELECT path,digest,CASE WHEN min(status)=max(status) THEN min(status) ELSE 'mixed' END "
        "FROM code_file GROUP BY path,digest ORDER BY path"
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
