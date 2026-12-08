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
from typing import Literal, TypedDict

from .explorer_source import Row, _number, _source_path, _text
from .explorer_store import SnapshotIdentity

_ANSWER_BYTES = 16 * 1024
_TEXT_CHARS = 300
_NO_VERDICT = "this snapshot holds no contract verdict; scan again with a contract"
_NO_PREMISES = "this snapshot does not record premise data; scan again with a contract"
_STALE = "project inputs changed since this snapshot; run a new scan for a current verdict"
_OVERSIZED = "verdict data exceed the snapshot answer limit; use archkeel validate --json"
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
    UNKNOWN = "unknown"


_Shape = Callable[[list[Row]], Row]


@dataclass(frozen=True, slots=True)
class Finding:
    """One violation of a rule, as the core reported it."""

    rule: str
    subject: str
    at: str | None
    basis: Basis
    components: tuple[str, ...]
    detail: Mapping[str, object] | None = None


@dataclass(frozen=True, slots=True)
class Unknown:
    """One part that the core did not decide. A gap is never proven."""

    kind: str
    subject: str
    reason: str
    at: str | None
    action: str | None = None
    fact_id: str | None = None
    evidence: tuple[str, ...] = ()
    part: str | None = None
    subjects: tuple[str, ...] | None = None
    detail: str | None = None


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
        if finding.detail is not None:
            body["detail"] = finding.detail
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
        }
        if unknown.action is not None:
            body["action"] = unknown.action
        if unknown.fact_id is not None:
            body["fact_id"] = unknown.fact_id
            body["evidence_ids"] = unknown.evidence
        if unknown.part is not None:
            body["part"] = unknown.part
        if unknown.subjects is not None:
            body["subjects"] = unknown.subjects
        if unknown.detail is not None:
            body["detail"] = unknown.detail
        connection.execute(
            "INSERT INTO gap VALUES (?,?,?)", (f"{number:08d}", unknown.kind, json.dumps(body))
        )


class _UntrustedText(TypedDict):
    text: str
    untrusted: Literal[True]
    truncated: bool


def _untrusted(text: str) -> _UntrustedText:
    return {"text": text[:_TEXT_CHARS], "untrusted": True, "truncated": len(text) > _TEXT_CHARS}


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


def _freshness(db: sqlite3.Connection, root: Path, current: SnapshotIdentity | None) -> Row:
    has_source = db.execute("SELECT 1 FROM sqlite_schema WHERE name='source'").fetchone()
    inputs = list(db.execute("SELECT path,digest FROM source ORDER BY path")) if has_source else []
    has_snapshot = db.execute("SELECT 1 FROM sqlite_schema WHERE name='snapshot'").fetchone()
    saved = db.execute("SELECT source,contract FROM snapshot").fetchone() if has_snapshot else None
    if current is None or saved is None or not saved[0] or not saved[1]:
        return {
            "freshness": _Freshness.UNKNOWN,
            "changed_inputs": [],
            "freshness_reason": "The snapshot identity is not available for comparison.",
            "action": "Run a new scan to obtain a current verdict.",
        }
    changed = [name for name, digest in inputs if not _same_input(root, name, digest)]
    if not changed and (current.source, current.contract) == (saved[0], saved[1]):
        return {
            "freshness": _Freshness.FRESH,
            "changed_inputs": [],
            "freshness_reason": "The inputs match; snapshot result integrity is not verified.",
        }
    shown = [name[:_TEXT_CHARS] for name in changed[:25]]
    while shown and len(json.dumps(shown).encode()) > _ANSWER_BYTES // 4:
        shown.pop()
    return {
        "freshness": _Freshness.STALE,
        "changed_inputs": shown,
        "changed_inputs_cut": len(shown) < len(changed)
        or any(len(name) > _TEXT_CHARS for name in changed[:25]),
        "action": _STALE,
    }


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


def _presentation(db: sqlite3.Connection, status: str) -> Row:
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='verdict_view'").fetchone() is not None:
        row = db.execute("SELECT body FROM verdict_view").fetchone()
        if row is not None:
            view: Row = json.loads(row[0])
            return view | {"status": status}
    return {"status": status, "label": None, "premise_ids": None, "reason": _NO_PREMISES}


def _verdict(
    db: sqlite3.Connection, root: Path, _args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    row = _stored(db)
    if row is None:
        return {"snapshot": snapshot, "status": None, "basis": Basis.UNKNOWN, "reason": _NO_VERDICT}
    status, exit_code, rules_violated, unknown, digest = row
    freshness = _freshness(db, root, current)
    view = _presentation(db, status)
    scope = _scope(db)
    return _bounded(
        scope
        | view
        | {
            "exit_code": exit_code,
            "historical": True,
            "violations": _count(db, "violation"),
            "rules_violated": rules_violated,
            "unknown": unknown,
            "gaps": _count(db, "gap"),
            "contract_digest": digest,
            "snapshot": snapshot,
        }
        | freshness
    )


def _verify(
    db: sqlite3.Connection, root: Path, args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    history = _verdict(db, root, args, snapshot, current)
    return {
        "exit_code": 2,
        "verdict": history,
        "reason": "A saved snapshot cannot prove a current verification. Run validate again.",
    }


def _page(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    table: str,
    where: tuple[str, tuple[str, ...]],
    shape: _Shape,
    current: SnapshotIdentity | None,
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
    freshness = _freshness(db, root, current)

    def page(shown: int) -> Row:
        cut = shown < len(fetched)
        return {
            "snapshot": snapshot,
            **freshness,
            **shape([json.loads(body) for _, body in fetched[:shown]]),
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


def _findings(
    db: sqlite3.Connection, root: Path, args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    condition, params = "1=1", tuple[str, ...]()
    if rule := _text(args, "rule", ""):
        condition, params = condition + " AND rule=?", (*params, rule)
    if component := _text(args, "component", ""):
        condition += (
            " AND EXISTS (SELECT 1 FROM json_each(violation.body,'$.components') WHERE value=?)"
        )
        params = (*params, component)

    def shape(items: list[Row]) -> Row:
        rules = sorted({str(item["rule"]) for item in items})
        marks = ",".join("?" * len(rules))
        text = dict(db.execute(f"SELECT rule,text FROM rationale WHERE rule IN ({marks})", rules))
        return {
            "items": [{key: item[key] for key in item if key != "components"} for item in items],
            "rationales": {rule: _untrusted(text[rule]) for rule in rules if rule in text},
        }

    return _page(db, root, args, snapshot, "violation", (condition, params), shape, current)


def _scan_premise(db: sqlite3.Connection) -> str | None:
    """The premise of the scan that made the snapshot; `None` for a snapshot that holds no frame."""
    has_frame = db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='frame'"
    ).fetchone()
    stored = db.execute("SELECT document FROM frame").fetchone() if has_frame else None
    return None if stored is None else str(json.loads(stored[0]).get("premise") or "")


def _unknowns(
    db: sqlite3.Connection, root: Path, args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    condition, params = "1=1", tuple[str, ...]()
    if kind := _text(args, "kind", ""):
        condition, params = condition + " AND kind=?", (kind,)

    stated = _scan_premise(db)
    # One shape with and without a frame: `frame` says whether an empty text is a stated premise.
    premise = {**_untrusted(stated or ""), "frame": stated is not None}

    def shape(items: list[Row]) -> Row:
        return {
            "items": [item | {"reason": _untrusted(str(item["reason"]))} for item in items],
            "scope_premise": premise,
        }

    return _page(db, root, args, snapshot, "gap", (condition, params), shape, current)


def _rules(
    db: sqlite3.Connection, root: Path, args: Row, snapshot: str, current: SnapshotIdentity | None
) -> Row:
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='rule_verdict'").fetchone() is None:
        raise ValueError("this snapshot holds no rule rows; scan again with a contract")
    stored = _stored(db)
    if stored is None:
        raise ValueError(_NO_VERDICT)
    view = _presentation(db, stored[0])

    def shape(items: list[Row]) -> Row:
        return {
            "verdict": view,
            "items": items,
        }

    return _page(db, root, args, snapshot, "rule_verdict", ("1=1", ()), shape, current)


_LISTS = ("findings", "gaps", "unknown", "premises")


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
    pages = {name: published.get(name, [])[start : start + limit] for name in _LISTS}
    more = any(len(published.get(name, [])) > start + limit for name in _LISTS)
    return _bounded(
        {
            "snapshot": snapshot,
            "kind": kind,
            "verification": summary | pages | {"kind": kind},
            "next_cursor": str(start + limit) if more else None,
        }
        | freshness
    )


_ANSWERS: Mapping[
    str, Callable[[sqlite3.Connection, Path, Row, str, SnapshotIdentity | None], Row]
] = {
    "verdict": _verdict,
    "verify": _verify,
    "findings": _findings,
    "unknowns": _unknowns,
    "rules": _rules,
    "verification": _verification,
}
