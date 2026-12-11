# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep the verdict rows of the core frame in a snapshot and answer three bounded questions.

The rows are a copy of what Eval decided and Report published. Nothing here decides a verdict
(AD-1084).
"""

import hashlib
import json
import sqlite3
from collections.abc import Callable, Mapping
from enum import StrEnum
from pathlib import Path, PurePosixPath
from typing import Literal, TypedDict

from .explorer.snapshot.store import SnapshotIdentity
from .explorer_finding import Basis as Basis
from .explorer_finding import Finding as Finding
from .explorer_finding import Unknown as Unknown
from .explorer_finding import VerdictRows as VerdictRows
from .explorer_finding import (
    finding_row_body,
    finding_sort_key,
    present_finding,
    store_access_conformance,
    unknown_row_body,
)
from .explorer_map_relations import _scope_clauses
from .explorer_records import _frame_revision
from .explorer_source import Row, _number, _source_path, _text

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
    "CREATE TABLE access_conformance(id INTEGER PRIMARY KEY,source_component TEXT,"
    "target_component TEXT,body TEXT)",
    "CREATE INDEX access_conformance_pair ON access_conformance(source_component,target_component)",
)


class _Freshness(StrEnum):
    """Whether the inputs that the snapshot binds still match."""

    FRESH = "fresh"
    STALE = "stale"
    UNKNOWN = "unknown"


_Db = sqlite3.Connection
_Shape = Callable[[list[Row]], Row]
_Current = SnapshotIdentity | None
_Digests = Mapping[str, str] | None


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
        "INSERT INTO rule_verdict VALUES (?,?)", [(r["rule"], json.dumps(r)) for r in rows.rules]
    )
    connection.executemany("INSERT INTO source VALUES (?,?)", sorted(rows.sources.items()))
    connection.executemany(
        "INSERT INTO excluded VALUES (?)", [(p,) for p in sorted(set(rows.excluded))]
    )
    # Preserve Core's `verification.findings` order so `findings()` matches `verification()`.
    ordered_findings = (
        rows.findings
        if all(finding.canonical is not None for finding in rows.findings)
        else sorted(rows.findings, key=finding_sort_key)
    )
    for number, finding in enumerate(ordered_findings):
        connection.execute(
            "INSERT INTO violation VALUES (?,?,?)",
            (f"{number:08d}", finding.rule, json.dumps(finding_row_body(finding))),
        )
    ordered_unknowns = sorted(
        rows.unknowns, key=lambda r: (r.kind, r.subject, r.at or "", r.reason)
    )
    for number, unknown in enumerate(ordered_unknowns):
        connection.execute(
            "INSERT INTO gap VALUES (?,?,?)",
            (f"{number:08d}", unknown.kind, json.dumps(unknown_row_body(unknown))),
        )
    store_access_conformance(connection, rows.access_conformance)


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
    if path.is_absolute() or not path.parts or ".." in path.parts or set(name) & set("\\\0:"):
        return False
    parent = (root / path.parent).resolve(strict=True)
    if not parent.is_relative_to(root.resolve()) or not parent.is_dir():
        return False
    try:
        (parent / path.name).lstat()
        return False
    except FileNotFoundError:
        return True


def _same_input(root: Path, name: str, digest: str | None) -> bool:
    try:
        if digest is None:
            return _required_absent(root, name)
        with _source_path(root, name).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest() == digest
    except (OSError, ValueError, RuntimeError):
        return False


def _input_matches(root: Path, name: str, digest: str | None, digests: _Digests) -> bool:
    if digests is not None and digest is not None:
        return digests.get(name) == digest
    return _same_input(root, name, digest)


def _has_table(db: sqlite3.Connection, name: str) -> bool:
    return db.execute("SELECT 1 FROM sqlite_schema WHERE name=?", (name,)).fetchone() is not None


def _freshness(
    db: sqlite3.Connection, root: Path, current: _Current, digests: _Digests = None
) -> Row:
    inputs = (
        list(db.execute("SELECT path,digest FROM source ORDER BY path"))
        if _has_table(db, "source")
        else []
    )
    saved = (
        db.execute("SELECT revision,source,contract FROM snapshot").fetchone()
        if _has_table(db, "snapshot")
        else None
    )
    if current is None or saved is None or not all(saved):
        return {
            "freshness": _Freshness.UNKNOWN,
            "changed_inputs": [],
            "freshness_reason": "The snapshot identity is not available for comparison.",
            "action": "Run a new scan to obtain a current verdict.",
        }
    changed = [name for name, digest in inputs if not _input_matches(root, name, digest, digests)]
    if not changed and (current.revision, current.source, current.contract) == tuple(saved):
        return {
            "freshness": _Freshness.FRESH,
            "changed_inputs": [],
            "freshness_reason": "The inputs match; snapshot result integrity is not verified.",
        }
    shown = [name[:_TEXT_CHARS] for name in changed[:25]]
    while shown and len(json.dumps(shown).encode()) > _ANSWER_BYTES // 4:
        shown.pop()
    cut = len(shown) < len(changed) or any(len(name) > _TEXT_CHARS for name in changed[:25])
    return {
        "freshness": _Freshness.STALE,
        "changed_inputs": shown,
        "changed_inputs_cut": cut,
        "action": _STALE,
    }


def _count(
    db: sqlite3.Connection, table: str, where: str = "1=1", params: tuple[str, ...] = ()
) -> int:
    return int(db.execute(f"SELECT count(*) FROM {table} WHERE {where}", params).fetchone()[0])


def _stored(db: sqlite3.Connection) -> tuple[str, int, int, int, str | None] | None:
    # A snapshot of an older format has no table, and an observed scan has no row.
    if not _has_table(db, "verdict"):
        return None
    row = db.execute(
        "SELECT status,exit_code,rules_violated,unknown,contract_digest FROM verdict"
    ).fetchone()
    return None if row is None else tuple(row)


def _scope(db: sqlite3.Connection) -> Row:
    """The test sources that the scan left out; a snapshot of an older format says nothing."""
    if not _has_table(db, "excluded"):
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
    if _has_table(db, "verdict_view"):
        row = db.execute("SELECT body FROM verdict_view").fetchone()
        if row is not None:
            view: Row = json.loads(row[0])
            return view | {"status": status}
    return {"status": status, "label": None, "premise_ids": None, "reason": _NO_PREMISES}


def _verdict(
    db: _Db, root: Path, _args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    contract_revision, git_head = _frame_revision(db)
    row = _stored(db)
    if row is None:
        return {
            "snapshot": snap,
            "status": None,
            "basis": Basis.UNKNOWN,
            "reason": _NO_VERDICT,
            "contract_revision": contract_revision,
            "git_head": git_head,
            "kind": "historical",
        }
    status, exit_code, rules_violated, unknown, digest = row
    freshness = _freshness(db, root, current, digests)
    identity_known = isinstance(contract_revision, str) and bool(contract_revision.strip())
    kind = (
        "current" if freshness["freshness"] == _Freshness.FRESH and identity_known else "historical"
    )
    return _bounded(
        _scope(db)
        | _presentation(db, status)
        | {
            "exit_code": exit_code,
            "historical": True,
            "violations": _count(db, "violation"),
            "rules_violated": rules_violated,
            "unknown": unknown,
            "gaps": _count(db, "gap"),
            "contract_digest": digest,
            "contract_revision": contract_revision,
            "git_head": git_head,
            "kind": kind,
            "snapshot": snap,
        }
        | freshness
    )


def _verify(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    history = _verdict(db, root, args, snap, current, digests)
    identity = ("snapshot", "contract_revision", "git_head", "contract_digest", "freshness", "kind")
    return {
        "exit_code": 2,
        "verdict": history,
        **{key: history.get(key) for key in identity},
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
    current: _Current,
    digests: _Digests = None,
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
    freshness = _freshness(db, root, current, digests)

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


def _finding_where(args: Row) -> tuple[str, tuple[str, ...]]:
    """Build SQL WHERE clause and bound params for canonical finding filters."""
    condition, params = "1=1", tuple[str, ...]()
    if rule := _text(args, "rule", ""):
        condition, params = condition + " AND rule=?", (*params, rule)
    if component := _text(args, "component", ""):
        condition += (
            " AND EXISTS (SELECT 1 FROM json_each(violation.body,'$.components') WHERE value=?)"
        )
        params = (*params, component)
    if consumer := _text(args, "consumer", ""):
        condition += " AND json_extract(violation.body,'$.source_component')=?"
        params = (*params, consumer)
    if provider := _text(args, "provider", ""):
        condition += " AND json_extract(violation.body,'$.target_component')=?"
        params = (*params, provider)
    if cause := _text(args, "cause", ""):
        condition += " AND json_extract(violation.body,'$.cause')=?"
        params = (*params, cause)
    return condition, params


def _findings(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    where = _finding_where(args)

    def shape(items: list[Row]) -> Row:
        rules = sorted({str(item["rule"]) for item in items})
        marks = ",".join("?" * len(rules))
        text = dict(db.execute(f"SELECT rule,text FROM rationale WHERE rule IN ({marks})", rules))
        element_cache: dict[tuple[str, str], str | None] = {}
        return {
            "items": [present_finding(db, item, cache=element_cache) for item in items],
            "rationales": {rule: _untrusted(text[rule]) for rule in rules if rule in text},
        }

    return _page(db, root, args, snap, "violation", where, shape, current, digests)


def _scan_premise(db: _Db) -> str | None:
    """The premise of the scan that made the snapshot; `None` for a snapshot that holds no frame."""
    if not _has_table(db, "frame"):
        return None
    stored = db.execute("SELECT document FROM frame").fetchone()
    return None if stored is None else str(json.loads(stored[0]).get("premise") or "")


def _unknowns(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    kind = _text(args, "kind", "")
    where = ("kind=?", (kind,)) if kind else ("1=1", ())
    stated = _scan_premise(db)
    # One shape with and without a frame: `frame` says whether an empty text is a stated premise.
    premise = {**_untrusted(stated or ""), "frame": stated is not None}

    def shape(items: list[Row]) -> Row:
        return {
            "items": [item | {"reason": _untrusted(str(item["reason"]))} for item in items],
            "scope_premise": premise,
        }

    return _page(db, root, args, snap, "gap", where, shape, current, digests)


def _rules(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    if not _has_table(db, "rule_verdict"):
        raise ValueError("this snapshot holds no rule rows; scan again with a contract")
    stored = _stored(db)
    if stored is None:
        raise ValueError(_NO_VERDICT)
    view = _presentation(db, stored[0])
    return _page(
        db,
        root,
        args,
        snap,
        "rule_verdict",
        ("1=1", ()),
        lambda items: {"verdict": view, "items": items},
        current,
        digests,
    )


_Answer = Callable[[sqlite3.Connection, Path, Row, str, _Current, _Digests], Row]
_ANSWERS: Mapping[str, _Answer] = {
    "verdict": _verdict,
    "verify": _verify,
    "findings": _findings,
    "unknowns": _unknowns,
    "rules": _rules,
}


def _scoped_findings(
    db: sqlite3.Connection,
    consumer: str,
    provider: str,
    component: str,
    direction: str,
    scope_only: bool,
) -> list[Row]:
    """Query indexed `violation` rows matching the requested review scope."""
    if not _has_table(db, "violation"):
        return []
    clauses, params = _scope_clauses(
        consumer,
        provider,
        component,
        direction,
        scope_only,
        "json_extract(body,'$.source_component')",
        "json_extract(body,'$.target_component')",
        "EXISTS (SELECT 1 FROM json_each(body,'$.components') WHERE value=?)",
    )
    where = " AND ".join(clauses) if clauses else "1=1"
    rows = db.execute(f"SELECT body FROM violation WHERE {where} ORDER BY id", params).fetchall()
    element_cache: dict[tuple[str, str], str | None] = {}
    return [present_finding(db, json.loads(raw), cache=element_cache) for (raw,) in rows]


def _is_contract_path(rel: str) -> bool:
    return rel in {"archkeel.toml", ".archkeel.json"} or rel.endswith("/.archkeel.json")


def _file_matches(root: Path, rel: str, digest: str, digests: Mapping[str, str] | None) -> bool:
    if digests is not None:
        return digests.get(rel) == digest
    try:
        with _source_path(root, rel).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest() == digest
    except (OSError, ValueError):
        return False
