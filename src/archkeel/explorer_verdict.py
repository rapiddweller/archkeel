# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep the verdict rows of the core frame in a snapshot and answer three bounded questions.

The rows are a copy of what the core decided. Nothing here decides a verdict (AD-1084).
"""

import hashlib
import json
import sqlite3
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path, PurePosixPath

from .explorer_source import Row, _number, _source_path, _text

_ANSWER_BYTES = 16 * 1024
_TEXT_CHARS = 300
_NO_VERDICT = "this snapshot holds no contract verdict; scan again with a contract"
_NO_PREMISES = "this snapshot does not record premise data; scan again with a contract"
_STALE_PREMISES = "the snapshot is stale: an input changed; run archkeel validate to check again"
_NO_PATTERN_INPUTS = "this snapshot does not record launch inputs; scan again to check approvals"
_OVERSIZED = "verdict data exceed the snapshot answer limit; use archkeel validate --json"
_RECORDED_PASS = "PASS"
_SCHEMA = (
    "CREATE TABLE verdict(status TEXT,exit_code INTEGER,rules_violated INTEGER,unknown INTEGER,"
    "contract_digest TEXT)",
    "CREATE TABLE verdict_view(body TEXT)",
    "CREATE TABLE rationale(rule TEXT PRIMARY KEY,text TEXT)",
    "CREATE TABLE rule_verdict(id TEXT PRIMARY KEY,body TEXT)",
    "CREATE TABLE violation(id TEXT PRIMARY KEY,rule TEXT,body TEXT)",
    "CREATE INDEX violation_rule ON violation(rule,id)",
    "CREATE TABLE gap(id TEXT PRIMARY KEY,kind TEXT,body TEXT)",
    "CREATE INDEX gap_kind ON gap(kind,id)",
    "CREATE TABLE source(path TEXT PRIMARY KEY,digest TEXT)",
    "CREATE TABLE pattern_input(path TEXT NOT NULL,digest TEXT)",
    "CREATE TABLE excluded(path TEXT PRIMARY KEY)",
)


class Basis(StrEnum):
    """How sure ArchKeel is about one row. Nothing is inferred."""

    PROVEN = "proven"
    # The row rests on a possible import that the contract declares, not on an observed one.
    DECLARED = "declared"
    UNKNOWN = "unknown"


class _Freshness(StrEnum):
    """Whether the inputs that the snapshot binds still match."""

    FRESH = "fresh"
    STALE = "stale"
    UNVERIFIED = "unverified"


_Shape = Callable[[list[Row], _Freshness], Row]


@dataclass(frozen=True, slots=True)
class Finding:
    """One violation of a rule, as the core reported it."""

    rule: str
    subject: str
    at: str | None
    basis: Basis
    components: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class Unknown:
    """One part that the core did not decide. A gap is never proven."""

    kind: str
    subject: str
    reason: str
    at: str | None
    action: str | None = None


@dataclass(frozen=True, slots=True)
class VerdictRows:
    """The verdict of one scan, ready to store."""

    status: str
    exit_code: int
    rules_violated: int
    unknown_rules: int
    contract_digest: str | None
    rationales: Mapping[str, str]
    findings: tuple[Finding, ...]
    unknowns: tuple[Unknown, ...]
    # Digest of each file that the scan assessed, to tell later whether the verdict is stale.
    sources: Mapping[str, str]
    # The paths that the scan left out as test sources (AD-1119).
    excluded: tuple[str, ...] = ()
    rules: tuple[Mapping[str, object], ...] = ()
    presentation: Mapping[str, object] | None = None
    pattern_inputs: tuple[tuple[str, str | None], ...] = ()


def _located(at: str | None) -> Row:
    return {} if at is None else {"at": at}


def _store(connection: sqlite3.Connection, rows: VerdictRows | None) -> None:
    """Create the tables. A scan without a contract verdict leaves them empty."""
    for statement in _SCHEMA:
        connection.execute(statement)
    if rows is None:
        return
    connection.execute(
        "INSERT INTO verdict VALUES (?,?,?,?,?)",
        (
            rows.status,
            rows.exit_code,
            rows.rules_violated,
            rows.unknown_rules,
            rows.contract_digest,
        ),
    )
    if rows.presentation is not None:
        connection.execute("INSERT INTO verdict_view VALUES (?)", (json.dumps(rows.presentation),))
    connection.executemany("INSERT INTO rationale VALUES (?,?)", sorted(rows.rationales.items()))
    connection.executemany(
        "INSERT INTO rule_verdict VALUES (?,?)",
        [(row["rule"], json.dumps(row)) for row in rows.rules],
    )
    connection.executemany("INSERT INTO source VALUES (?,?)", sorted(rows.sources.items()))
    connection.executemany("INSERT INTO pattern_input VALUES (?,?)", rows.pattern_inputs)
    connection.executemany(
        "INSERT INTO excluded VALUES (?)", [(p,) for p in sorted(set(rows.excluded))]
    )
    # Numbered after sorting, so the id order is the row order and equal input gives equal bytes.
    for number, finding in enumerate(
        sorted(rows.findings, key=lambda row: (row.rule, row.subject, row.at or ""))
    ):
        body = {
            "rule": finding.rule,
            "basis": finding.basis,
            "subject": finding.subject,
            **_located(finding.at),
            "components": finding.components,
        }
        connection.execute(
            "INSERT INTO violation VALUES (?,?,?)",
            (f"{number:08d}", finding.rule, json.dumps(body)),
        )
    for number, unknown in enumerate(
        sorted(rows.unknowns, key=lambda row: (row.kind, row.subject, row.at or "", row.reason))
    ):
        body = {
            "kind": unknown.kind,
            "basis": Basis.UNKNOWN,
            "subject": unknown.subject,
            "reason": unknown.reason,
            **_located(unknown.at),
            # The snapshot scan reads no baseline file, so no baseline accepts a gap here.
            "accepted_by_baseline": False,
        }
        if unknown.action is not None:
            body["action"] = unknown.action
        connection.execute(
            "INSERT INTO gap VALUES (?,?,?)", (f"{number:08d}", unknown.kind, json.dumps(body))
        )


def _untrusted(text: str) -> Row:
    return {"text": text[:_TEXT_CHARS], "untrusted": True}


def _bounded(answer: Row) -> Row:
    if len(json.dumps(answer).encode()) > _ANSWER_BYTES:
        raise ValueError(_OVERSIZED)
    return answer


def _required_absent(root: Path, name: str) -> bool:
    path = PurePosixPath(name)
    if (
        path.is_absolute()
        or not path.parts
        or ".." in path.parts
        or any(c in name for c in "\\\0:")
    ):
        return False
    parent = (root / path.parent).resolve(strict=True)
    if not parent.is_relative_to(root.resolve()) or not parent.is_dir():
        return False
    try:
        (parent / path.name).lstat()
    except FileNotFoundError:
        return True
    return False


def _same_input(root: Path, name: str, digest: str | None) -> bool:
    try:
        if digest is None:
            return _required_absent(root, name)
        with _source_path(root, name).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest() == digest
    except (OSError, ValueError, RuntimeError):
        return False


def _freshness(db: sqlite3.Connection, root: Path) -> _Freshness:
    inputs = "SELECT path,digest FROM source"
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='pattern_input'").fetchone():
        inputs += " UNION SELECT path,digest FROM pattern_input"
    elif db.execute("SELECT 1 FROM sqlite_schema WHERE name='verdict_view'").fetchone():
        return _Freshness.UNVERIFIED
    if not all(_same_input(root, name, digest) for name, digest in db.execute(inputs)):
        return _Freshness.STALE
    return _Freshness.FRESH


def _count(
    db: sqlite3.Connection, table: str, where: str = "1=1", params: tuple[str, ...] = ()
) -> int:
    return int(db.execute(f"SELECT count(*) FROM {table} WHERE {where}", params).fetchone()[0])


def _stored(db: sqlite3.Connection) -> tuple[str, int, int, int, str | None] | None:
    # A snapshot of an older format has no table, and an observed scan has no row.
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='verdict'").fetchone() is None:
        return None
    row = db.execute(
        "SELECT status,exit_code,rules_violated,unknown,contract_digest FROM verdict"
    ).fetchone()
    return None if row is None else tuple(row)


def _scope(db: sqlite3.Connection) -> Row:
    """The test sources that the scan left out; a snapshot of an older format says nothing."""
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='excluded'").fetchone() is None:
        return {"excluded_sources": None}
    total = _count(db, "excluded")
    shown = [
        str(row[0])[:_TEXT_CHARS]
        for row in db.execute("SELECT path FROM excluded ORDER BY path LIMIT 25")
    ]
    # The answer keeps its byte bound (AD-1084): the list gets a quarter of it.
    while shown and len(json.dumps(shown).encode()) > _ANSWER_BYTES // 4:
        shown.pop()
    return {
        "excluded_sources": total,
        "excluded_paths": shown,
        "excluded_paths_cut": len(shown) < total,
        "scope": (
            "test sources are left out of this view; "
            "`validate` keeps them unless the config says otherwise"
        ),
    }


def _legacy_view(status: str) -> Row:
    # Legacy rows omit empty premise IDs, and they can omit other kinds of premise.
    if status == _RECORDED_PASS:
        return {
            "status": "UNKNOWN",
            "label": "UNKNOWN",
            "premise_ids": None,
            "recorded_status": status,
            "reason": _NO_PREMISES,
        }
    return {"status": status, "label": status, "premise_ids": None}


def _has_premise_data(row: Row) -> bool:
    return isinstance(row.get("label"), str) and isinstance(row.get("premise_ids"), list)


def _presentation(db: sqlite3.Connection, status: str) -> Row:
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='verdict_view'").fetchone() is not None:
        row = db.execute("SELECT body FROM verdict_view").fetchone()
        if row is not None:
            view: Row = json.loads(row[0])
            if _has_premise_data(view):
                return view
    return _legacy_view(status)


def _rule_presentation(item: Row) -> Row:
    if _has_premise_data(item):
        return item
    view = _legacy_view(str(item["status"]))
    if ids := item.get("premise_ids"):
        view["recorded_premise_ids"] = ids
    return item | view


def _current_view(view: Row, freshness: _Freshness) -> Row:
    if freshness is _Freshness.FRESH or not view.get("premise_ids"):
        return view
    return view | {
        "status": "UNKNOWN",
        "label": "UNKNOWN",
        "recorded_status": view["status"],
        "recorded_premise_ids": view["premise_ids"],
        "premise_ids": [],
        "reason": _STALE_PREMISES if freshness is _Freshness.STALE else _NO_PATTERN_INPUTS,
    }


def _verdict(db: sqlite3.Connection, root: Path, _args: Row, snapshot: str) -> Row:
    row = _stored(db)
    if row is None:
        return {"snapshot": snapshot, "status": None, "basis": Basis.UNKNOWN, "reason": _NO_VERDICT}
    status, exit_code, rules_violated, unknown, digest = row
    freshness = _freshness(db, root)
    view = _current_view(_presentation(db, status), freshness)
    scope = _scope(db)
    return _bounded(
        scope
        | view
        | {
            "exit_code": 2 if "recorded_status" in view else exit_code,
            "violations": _count(db, "violation"),
            "rules_violated": rules_violated,
            "unknown": unknown,
            "gaps": _count(db, "gap"),
            "contract_digest": digest,
            "freshness": freshness,
            "snapshot": snapshot,
        }
    )


def _page(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    table: str,
    where: tuple[str, tuple[str, ...]],
    shape: _Shape,
) -> Row:
    """One bounded page. Rows beyond the limit or the byte budget are cut and counted."""
    if _stored(db) is None:
        raise ValueError(_NO_VERDICT)
    condition, params = where
    limit = _number(args, "limit", 25, 100)
    cursor = _text(args, "cursor", "")
    fetched = db.execute(
        f"SELECT id,body FROM {table} WHERE {condition} AND id>? ORDER BY id LIMIT ?",
        (*params, cursor, limit + 1),
    ).fetchall()
    total = _count(db, table, condition, params)
    freshness = _freshness(db, root)

    def page(shown: int) -> Row:
        cut = shown < len(fetched)
        return {
            "snapshot": snapshot,
            "freshness": freshness,
            **shape([json.loads(body) for _, body in fetched[:shown]], freshness),
            "total": total,
            "truncated": cut,
            "next_cursor": fetched[shown - 1][0] if cut and shown else None,
        }

    shown = min(limit, len(fetched))
    result = page(shown)
    while shown and len(json.dumps(result).encode()) > _ANSWER_BYTES:
        shown -= 1
        result = page(shown)
    if fetched and not shown:
        raise ValueError(_OVERSIZED)
    return _bounded(result)


def _findings(db: sqlite3.Connection, root: Path, args: Row, snapshot: str) -> Row:
    condition, params = "1=1", tuple[str, ...]()
    if rule := _text(args, "rule", ""):
        condition, params = condition + " AND rule=?", (*params, rule)
    if component := _text(args, "component", ""):
        condition += (
            " AND EXISTS (SELECT 1 FROM json_each(violation.body,'$.components') WHERE value=?)"
        )
        params = (*params, component)

    def shape(items: list[Row], _freshness: _Freshness) -> Row:
        rules = sorted({str(item["rule"]) for item in items})
        marks = ",".join("?" * len(rules))
        text = dict(db.execute(f"SELECT rule,text FROM rationale WHERE rule IN ({marks})", rules))
        return {
            "items": [{key: item[key] for key in item if key != "components"} for item in items],
            "rationales": {rule: _untrusted(text[rule]) for rule in rules if rule in text},
        }

    return _page(db, root, args, snapshot, "violation", (condition, params), shape)


def _unknowns(db: sqlite3.Connection, root: Path, args: Row, snapshot: str) -> Row:
    condition, params = "1=1", tuple[str, ...]()
    if kind := _text(args, "kind", ""):
        condition, params = condition + " AND kind=?", (kind,)

    def shape(items: list[Row], _freshness: _Freshness) -> Row:
        return {"items": [item | {"reason": _untrusted(str(item["reason"]))} for item in items]}

    return _page(db, root, args, snapshot, "gap", (condition, params), shape)


def _rules(db: sqlite3.Connection, root: Path, args: Row, snapshot: str) -> Row:
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='rule_verdict'").fetchone() is None:
        raise ValueError("this snapshot holds no rule rows; scan again with a contract")
    stored = _stored(db)
    if stored is None:
        raise ValueError(_NO_VERDICT)
    view = _presentation(db, stored[0])

    def shape(items: list[Row], freshness: _Freshness) -> Row:
        return {
            "verdict": _current_view(view, freshness),
            "items": [_current_view(_rule_presentation(item), freshness) for item in items],
        }

    return _page(db, root, args, snapshot, "rule_verdict", ("1=1", ()), shape)


_ANSWERS: Mapping[str, Callable[[sqlite3.Connection, Path, Row, str], Row]] = {
    "verdict": _verdict,
    "findings": _findings,
    "unknowns": _unknowns,
    "rules": _rules,
}
