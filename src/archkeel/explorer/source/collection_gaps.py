# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""List the collection gaps of a Code store and put those that can hide a searched name first."""

from __future__ import annotations

import json
import re
import sqlite3
from bisect import bisect_left
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from ..records.locations import Row
from ..records.rows import record_object
from .call_evidence import DefinitionQuery, defines
from .files import fit_gap_rows, gap_reason_fields, read_snapshot_bytes

# A compiler message can fill the whole list. The start names the cause.
_REASON = 300
_LIST_BYTES = 2048
# The names and signs of one listed gap, without its values: no gap needs fewer bytes.
_ITEM_BYTES = 60
# One search reads at most this many files and bytes of source text.
_READ_FILES = 50
_READ_BYTES = 8 << 20
_CAN_HIDE = "g.kind IN ('exception_gap','collection_gap') AND g.line IS NOT NULL"
_UNREAD_FILE = "no_file_observation"


@dataclass(frozen=True, slots=True)
class _Hit:
    """One gap, the first line with the name in it, and the number of lines that it covers."""

    id: str | None
    part: str | None
    kind: str
    reason: str
    place: str
    lines: int
    # Each part of a qualified name is in the gap.
    complete: bool = True


def parts_without_calls(db: sqlite3.Connection) -> list[Row]:
    """The parts without calls that are linked to a target, each with the stored reason.

    The core records limitations only for a part with facts. A part whose code scan failed has no
    facts, only a `project_gap`.
    """
    failed = db.execute(
        "SELECT part, reason FROM code.code_file_gap WHERE kind='project_gap' ORDER BY seq"
    ).fetchall()
    silent = db.execute(
        "SELECT DISTINCT part, "
        "'the collector does not link calls to their targets: '||source_calls_state "
        "FROM code.code_file WHERE source_calls_state IN ('unsupported','not_requested') "
        "ORDER BY part"
    ).fetchall()
    return [
        {"part": part, "reason": reason if len(reason) <= _REASON else reason[:_REASON] + "…"}
        for part, reason in (*failed, *silent)
    ]


def call_limitations(missing: list[Row], raw: str | None) -> Row:
    """The parts without linked calls come first: a reader must not miss them."""
    recorded = json.loads(raw) if raw is not None else []
    if not isinstance(recorded, list):
        raise ValueError("invalid call coverage limitations")
    items = [*missing, *recorded]
    shown: list[Row] = []
    remaining = 2048
    for item in items:
        entry = record_object(item)
        if (
            "part" not in entry
            or not isinstance(entry["part"], str | None)
            or not isinstance(entry.get("reason"), str)
        ):
            raise ValueError("invalid call coverage limitation")
        remaining -= len(json.dumps(entry)) + 2
        if remaining < 0:
            break
        shown.append(entry)
    return {
        "call_coverage_limitations": shown,
        "call_coverage_limitations_total": len(items),
        "call_coverage_limitations_truncated": len(shown) < len(items),
    }


def list_gaps(db: sqlite3.Connection) -> Row:
    """Show project gaps before file gaps within the byte limit, and count all."""
    rows = db.execute(
        "SELECT json_extract(body,'$.id') AS id, part, kind, reason, "
        "json_group_array(evidence_id) FILTER (WHERE evidence_id IS NOT NULL) "
        "FROM code.code_file_gap "
        "GROUP BY part, id, CASE WHEN id IS NULL THEN seq END "
        "ORDER BY min(kind <> 'project_gap'), min(seq)"
    ).fetchall()
    if not rows:
        return {}
    items: Iterator[Row] = (
        {
            "id": key,
            "part": part,
            "kind": kind,
            **(gap_reason_fields(reason) if kind == "project_gap" else {"reason": reason}),
            "evidence": json.loads(sites),
        }
        for key, part, kind, reason, sites in rows
    )
    shown = fit_gap_rows(items)
    return {
        "collection_gaps": shown,
        "collection_gaps_total": len(rows),
        "collection_gaps_truncated": len(shown) < len(rows),
    }


def _hit_rows(db: sqlite3.Connection, hits: list[_Hit], place: str) -> Iterator[Row]:
    # More gaps than this cannot fit, and only these need their evidence.
    first = sorted(hits, key=_rank)[: _LIST_BYTES // _ITEM_BYTES]
    evidence: dict[tuple[str | None, str | None], list[str]] = {}
    for key, part, site in db.execute(
        "SELECT json_extract(body,'$.id'), part, evidence_id FROM code.code_file_gap WHERE "
        "evidence_id IS NOT NULL AND reason IN (SELECT value FROM json_each(?)) ORDER BY seq",
        (json.dumps([hit.reason for hit in first]),),
    ):
        evidence.setdefault((key, part), []).append(site)
    return (
        {
            "id": hit.id,
            "part": hit.part,
            "kind": hit.kind,
            "reason": hit.reason,
            "evidence": evidence.get((hit.id, hit.part), []),
            **({place: hit.place} if hit.place else {}),
        }
        for hit in first
    )


def missing_name(
    db: sqlite3.Connection, root: Path, query: DefinitionQuery
) -> tuple[Row, set[str]]:
    """Explain a search without a definition of that name by the gaps that can hide it.

    A hit states only that the name is in code with a gap. It can be a definition, a use or
    other text, for example a comment, and the reason of the gap says what the collector does not
    know there. The gap of an unresolved import (`source_resolution_gap`) cannot hide a definition,
    so it is no hit.
    A nested definition does not stand with its owner in the source: when `Outer.Inner` is in no
    gap as written, the answer shows the places of `Inner` and says that it searched only this part.
    """
    # Without a name and a file, there is nothing to search and no file to put first.
    if (not query.text and not query.file) or (query.text and defines(db, query)):
        return {}, set()
    files = db.execute(
        "SELECT f.path, f.part, f.digest, f.reason, (SELECT max(coalesce(g.end_line, g.line) "
        "- g.line) FROM code.code_file_gap g WHERE g.path=f.path AND g.part IS f.part "
        f"AND {_CAN_HIDE}) FROM code.code_file f WHERE :file IS NULL OR f.path=:file "
        "ORDER BY f.path, f.part",
        {"file": query.file},
    ).fetchall()
    unread_files = _unread_files(db) if any(row[3] == _UNREAD_FILE for row in files) else {}
    # A long gap hides more code than a gap of one line, so the limit cuts the short ones.
    files = sorted(
        (row for row in files if row[4] is not None or row[0] in unread_files),
        key=lambda row: (row[0] not in unread_files, -(row[4] or 0)),
    )
    parts = query.text.split(".")
    qualified = len(parts) > 1 and all(parts)
    words = [_word(part) for part in parts] if qualified else []
    name = _word(query.text)
    last = (parts[-1] if qualified else query.text).encode()
    hits: dict[object, _Hit] = {}
    nested: dict[object, _Hit] = {}
    budget = _READ_BYTES
    unread = max(0, len(files) - _READ_FILES)
    for path, part, digest, *_ in files[:_READ_FILES]:
        whole = unread_files.get(path, [])
        data = b"" if not query.text else read_snapshot_bytes(root, path, digest, budget)
        if data is None:
            unread += 1
            continue
        budget -= len(data)
        if last not in data:
            continue
        found = _hit_lines(data, name) if query.text else []
        # One text for both searches. The last part counts only when no gap has the full name.
        columns = [_hit_lines(data, word) for word in words]
        # A file can have thousands of gaps of one line. SQL drops those on other lines.
        lines = found + columns[-1] if columns else found
        for seq, line, end, key, kind, reason in db.execute(
            "SELECT g.seq, g.line, coalesce(g.end_line, g.line), json_extract(g.body,'$.id'), "
            "g.kind, g.reason FROM code.code_file_gap g WHERE g.path=:path AND g.part IS :part "
            f"AND {_CAN_HIDE} AND (:all OR g.end_line>g.line "
            "OR g.line IN (SELECT value FROM json_each(:lines))) "
            "UNION ALL SELECT g.seq, 1, :last, json_extract(g.body,'$.id'), g.kind, g.reason "
            "FROM code.code_file_gap g WHERE g.seq IN (SELECT value FROM json_each(:whole)) "
            "ORDER BY 1",
            {
                "path": path,
                "part": part,
                "all": not query.text,
                "lines": json.dumps(lines),
                "last": data.count(b"\n") + 1,
                "whole": json.dumps(whole),
            },
        ):
            complete = True
            target = hits
            if not query.text:
                place = ""
            elif (at := _within(found, line, end)) is not None:
                place = f"{path}:{at}"
            elif columns and (at := _within(columns[-1], line, end)) is not None:
                place = f"{path}:{at}"
                complete = all(_within(column, line, end) is not None for column in columns)
                target = nested
            else:
                continue
            hit = _Hit(key, part, kind, reason, place, end - line + 1, complete)
            identity = seq if key is None else (part, key)
            if (other := target.get(identity)) is None or _rank(hit) < _rank(other):
                target[identity] = hit
    last_part = bool(nested) and not hits
    chosen = nested if last_part else hits
    notes: set[str] = set()
    answer: Row = {}
    if chosen:
        place = "last_part_at" if last_part else "name_at"
        summary = list_gaps(db)
        listed = summary.get("collection_gaps")
        pinned = (
            [g for g in listed if isinstance(g, dict) and g.get("kind") == "project_gap"]
            if isinstance(listed, list)
            else []
        )
        # Keep ranked candidates unpacked so project rows and hits share one budget pass.
        shown = fit_gap_rows((*pinned, *_hit_rows(db, list(chosen.values()), place)))
        answer["collection_gaps"] = shown
        if isinstance(total := summary.get("collection_gaps_total"), int) and not isinstance(
            total, bool
        ):
            answer["collection_gaps_total"] = total
            answer["collection_gaps_truncated"] = len(shown) < total
    if last_part:
        notes.add("last_part_in_code_with_gaps")
        answer |= {"last_part": parts[-1], "collection_gaps_with_last_part": len(nested)}
    elif hits and query.text:
        notes.add("name_in_code_with_gaps")
        answer["collection_gaps_with_name"] = len(hits)
    if unread:
        notes.add("gap_files_not_searched")
        answer["gap_files_not_searched"] = unread
    return answer, notes


def _rank(hit: _Hit) -> tuple[bool, int]:
    """All parts of a name first, then the gap with the most lines."""
    return not hit.complete, -hit.lines


def _unread_files(db: sqlite3.Connection) -> dict[str, list[int]]:
    """The gaps of each file without any observation. Such a gap can name one line of the file, or
    only the file, as the subject `path:line`. The whole text is unread in both cases."""
    unread: dict[str, list[int]] = {}
    for path, seq in db.execute(
        "SELECT f.path, g.seq FROM code.code_file_gap g, json_each(g.body,'$.subjects') s "
        "JOIN code.code_file f ON f.path=rtrim(rtrim(s.value,'0123456789'),':') "
        "WHERE g.kind='exception_gap' AND f.reason=?",
        (_UNREAD_FILE,),
    ):
        unread.setdefault(path, []).append(seq)
    return unread


def _word(text: str) -> re.Pattern[bytes]:
    """The text with no ASCII letter, digit, `_` or `$` after it. It starts with the plain text, so
    the search is fast. `_in_word` checks the rest."""
    return re.compile(re.escape(text.encode()) + rb"(?![\w$])")


def _in_word(data: bytes, start: int, end: int) -> bool:
    """A character of up to four UTF-8 bytes beside the match can continue an identifier."""
    before = data[max(0, start - 4) : start].decode(errors="ignore")[-1:]
    after = data[end : end + 4].decode(errors="ignore")[:1]
    return before == "$" or any(c and f"a{c}".isidentifier() for c in (before, after))


def _within(lines: list[int], start: int, end: int) -> int | None:
    """The first of the sorted lines from start to end."""
    at = bisect_left(lines, start)
    return lines[at] if at < len(lines) and lines[at] <= end else None


def _hit_lines(data: bytes, name: re.Pattern[bytes]) -> list[int]:
    """The line of each match, in one pass over the text."""
    lines: list[int] = []
    line, seen = 1, 0
    for match in name.finditer(data):
        if _in_word(data, *match.span()):
            continue
        line += data.count(b"\n", seen, match.start())
        seen = match.start()
        lines.append(line)
    return lines
