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
from .explorer_filters import (
    FindingFilter,
    FindingGroup,
    number_arg,
    require_component,
    require_rule,
    text_arg,
)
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
from .explorer_finding_pages import compact_finding, finding_detail
from .explorer_pages import ANSWER_BYTES, OVERSIZED, bounded
from .explorer_records import frame_summary, has_table
from .explorer_rule_causes import with_causes
from .explorer_source import Row, _source_path

_TEXT_CHARS = 300
NO_VERDICT = "this snapshot holds no contract verdict; scan again with a contract"
_NO_PREMISES = "this snapshot does not record premise data; scan again with a contract"
_STALE = "project inputs changed since this snapshot; run a new scan for a current verdict"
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
    # Atlas counts verdicts per pair without decoding every access record on first use.
    "CREATE INDEX access_conformance_pair ON access_conformance("
    "source_component,target_component,json_extract(body,'$.verdict'))",
)


class Freshness(StrEnum):
    """Whether the inputs that the snapshot binds still match."""

    FRESH = "fresh"
    STALE = "stale"
    UNKNOWN = "unknown"


_Db = sqlite3.Connection
_Shape = Callable[[list[Row]], Row]
_Current = SnapshotIdentity | None
_Digests = Mapping[str, str] | None


def store_verdict(connection: sqlite3.Connection, rows: VerdictRows | None) -> None:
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


def untrusted_text(text: str) -> _UntrustedText:
    """Mark and bound text from outside the application."""
    return {"text": text[:_TEXT_CHARS], "untrusted": True, "truncated": len(text) > _TEXT_CHARS}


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


def same_input(root: Path, name: str, digest: str | None) -> bool:
    """Check whether an input file still has the recorded digest."""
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
    return same_input(root, name, digest)


def snapshot_freshness(
    db: sqlite3.Connection, root: Path, current: _Current, digests: _Digests = None
) -> Row:
    """Describe the freshness of a stored snapshot."""
    inputs = (
        list(db.execute("SELECT path,digest FROM source ORDER BY path"))
        if has_table(db, "source")
        else []
    )
    saved = (
        db.execute("SELECT revision,source,contract FROM snapshot").fetchone()
        if has_table(db, "snapshot")
        else None
    )
    if current is None or saved is None or not all(saved):
        return {
            "freshness": Freshness.UNKNOWN,
            "changed_inputs": [],
            "freshness_reason": "The snapshot identity is not available for comparison.",
            "action": "Run a new scan to obtain a current verdict.",
        }
    changed = [name for name, digest in inputs if not _input_matches(root, name, digest, digests)]
    if not changed and (current.revision, current.source, current.contract) == tuple(saved):
        return {
            "freshness": Freshness.FRESH,
            "changed_inputs": [],
            "freshness_reason": "The inputs match; snapshot result integrity is not verified.",
        }
    shown = [name[:_TEXT_CHARS] for name in changed[:25]]
    while shown and len(json.dumps(shown).encode()) > ANSWER_BYTES // 4:
        shown.pop()
    cut = len(shown) < len(changed) or any(len(name) > _TEXT_CHARS for name in changed[:25])
    return {
        "freshness": Freshness.STALE,
        "changed_inputs": shown,
        "changed_inputs_cut": cut,
        "action": _STALE,
    }


def _count(
    db: sqlite3.Connection, table: str, where: str = "1=1", params: tuple[str, ...] = ()
) -> int:
    return int(db.execute(f"SELECT count(*) FROM {table} WHERE {where}", params).fetchone()[0])


def stored_verdict(db: sqlite3.Connection) -> tuple[str, int, int, int, str | None] | None:
    """Read the stored verdict when one exists."""
    # A snapshot of an older format has no table, and an observed scan has no row.
    if not has_table(db, "verdict"):
        return None
    row = db.execute(
        "SELECT status,exit_code,rules_violated,unknown,contract_digest FROM verdict"
    ).fetchone()
    return None if row is None else tuple(row)


def _scope(db: sqlite3.Connection) -> Row:
    """The test sources that the scan left out; a snapshot of an older format says nothing."""
    if not has_table(db, "excluded"):
        return {"excluded_sources": None}
    total = _count(db, "excluded")
    shown = [
        str(row[0])[:_TEXT_CHARS]
        for row in db.execute("SELECT path FROM excluded ORDER BY path LIMIT 25")
    ]
    # The answer keeps its byte bound (AD-1084): the list gets a quarter of it.
    while shown and len(json.dumps(shown).encode()) > ANSWER_BYTES // 4:
        shown.pop()
    return {
        "excluded_sources": total,
        "excluded_paths": shown,
        "excluded_paths_cut": len(shown) < total,
        "scope": "The verification snapshot excludes these test sources.",
    }


def _presentation(db: sqlite3.Connection, status: str) -> Row:
    if has_table(db, "verdict_view"):
        row = db.execute("SELECT body FROM verdict_view").fetchone()
        if row is not None:
            view: Row = json.loads(row[0])
            return view | {"status": status}
    return {"status": status, "label": None, "premise_ids": None, "reason": _NO_PREMISES}


def read_verdict(
    db: _Db, root: Path, _args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    """Read the verdict and its freshness."""
    contract_revision, git_head, gaps = frame_summary(db)
    row = stored_verdict(db)
    if row is None:
        return {
            "snapshot": snap,
            "status": None,
            "basis": Basis.UNKNOWN,
            "reason": NO_VERDICT,
            "contract_revision": contract_revision,
            "git_head": git_head,
            "kind": "historical",
        }
    status, exit_code, rules_violated, unknown, digest = row
    freshness = snapshot_freshness(db, root, current, digests)
    identity_known = isinstance(contract_revision, str) and bool(contract_revision.strip())
    kind = (
        "current" if freshness["freshness"] == Freshness.FRESH and identity_known else "historical"
    )
    return bounded(
        _scope(db)
        | _presentation(db, status)
        | {
            "exit_code": exit_code,
            "historical": True,
            "violations": _count(db, "violation"),
            "rules_violated": rules_violated,
            "unknown": unknown,
            "gaps": gaps,
            "contract_digest": digest,
            "contract_revision": contract_revision,
            "git_head": git_head,
            "kind": kind,
            "snapshot": snap,
        }
        | freshness
    )


def verify_snapshot(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    """Read the verification result for the current snapshot."""
    history = read_verdict(db, root, args, snap, current, digests)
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
    if stored_verdict(db) is None:
        raise ValueError(NO_VERDICT)
    condition, params = where
    limit = number_arg(args, "limit", 25, 100)
    cursor = text_arg(args, "cursor", "")
    fetched = db.execute(
        f"SELECT id,body FROM {table} WHERE {condition} AND id>? ORDER BY id LIMIT ?",
        (*params, cursor, limit + 1),
    ).fetchall()
    total = _count(db, table, condition, params)
    freshness = snapshot_freshness(db, root, current, digests)

    page = shape([json.loads(body) for _, body in fetched[:limit]])
    items = page.pop("items")
    assert isinstance(items, list)
    if table == "violation":
        items = [compact_finding(item, row[0]) for item, row in zip(items, fetched, strict=False)]
    header = {"snapshot": snapshot, **freshness, **page, "total": total}
    rationales = header.get("rationales")
    if isinstance(rationales, dict):
        header["rationales"] = {}

    def continuation(n: int) -> Row:
        cut = n < len(fetched)
        return {"truncated": cut, "next_cursor": fetched[n - 1][0] if cut and n else None}

    # Count each row and each distinct rationale once. json.dumps escapes non-ASCII.
    # Joining two non-empty objects replaces their inner braces with a comma and space.
    size = len(json.dumps(header | {"items": []}))
    rules: set[str] = set()
    shown = 0
    for n, item in enumerate(items, 1):
        size += len(json.dumps(item)) + (2 if n > 1 else 0)
        if isinstance(rationales, dict):
            rule = str(item["rule"])
            if rule in rationales and rule not in rules:
                size += len(json.dumps({rule: rationales[rule]})) - (0 if rules else 2)
                rules.add(rule)
        if size > ANSWER_BYTES:
            break
        if size + len(json.dumps(continuation(n))) <= ANSWER_BYTES:
            shown = n
    if fetched and not shown:
        raise ValueError(OVERSIZED)
    if isinstance(rationales, dict):
        included = {str(item["rule"]) for item in items[:shown]}
        header["rationales"] = {r: v for r, v in rationales.items() if r in included}
    return bounded(header | {"items": items[:shown]} | continuation(shown))


def finding_where(args: Row) -> tuple[str, tuple[str, ...]]:
    """Build SQL WHERE clause and bound params for canonical finding filters."""
    condition, params = "1=1", tuple[str, ...]()
    if rule := text_arg(args, "rule", ""):
        condition, params = condition + " AND rule=?", (*params, rule)
    if component := text_arg(args, "component", ""):
        condition += (
            " AND EXISTS (SELECT 1 FROM json_each(violation.body,'$.components') WHERE value=?)"
        )
        params = (*params, component)
    # A missing endpoint in one exact group is SQL NULL. In a search it is a wildcard.
    exact = FindingFilter.MATCH in args
    match = text_arg(args, FindingFilter.MATCH, "")
    if exact and (FindingFilter.GROUP_BY in args or match not in tuple(FindingGroup)):
        raise ValueError(
            "invalid match: expected pair_cause or pair_binding on individual findings"
        )
    if match == FindingGroup.PAIR_BINDING:
        condition += " AND json_extract(violation.body,'$.observed_binding') IS "
        if FindingFilter.BINDING in args:
            condition += "?"
            params = (*params, text_arg(args, FindingFilter.BINDING))
        else:
            condition += "NULL"
    elif FindingFilter.BINDING in args:
        raise ValueError("observed_binding requires match=pair_binding")
    for key, field in (("consumer", "source_component"), ("provider", "target_component")):
        column = f"json_extract(violation.body,'$.{field}')"
        if exact and key not in args:
            condition += f" AND {column} IS NULL"
        elif (value := text_arg(args, key, "")) or exact:
            condition += f" AND {column}=?"
            params = (*params, value)
    if (cause := text_arg(args, "cause", None if exact else "")) or exact:
        condition += " AND coalesce(json_extract(violation.body,'$.cause'),'')=?"
        params = (*params, cause)
    return condition, params


def read_findings(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    """Read a page of findings from the snapshot."""
    if detail_row := text_arg(args, "detail_row", ""):
        return finding_detail(db, snap, detail_row, text_arg(args, "detail_cursor", ""))
    where = finding_where(args)
    if has_table(db, "rule_verdict"):
        require_rule(db, text_arg(args, "rule", ""))
    require_component(db, text_arg(args, "component", ""))

    def shape(items: list[Row]) -> Row:
        rules = sorted({str(item["rule"]) for item in items})
        marks = ",".join("?" * len(rules))
        text = dict(db.execute(f"SELECT rule,text FROM rationale WHERE rule IN ({marks})", rules))
        element_cache: dict[tuple[str, str], str | None] = {}
        return {
            "items": [present_finding(db, item, cache=element_cache) for item in items],
            "rationales": {rule: untrusted_text(text[rule]) for rule in rules if rule in text},
        }

    return _page(db, root, args, snap, "violation", where, shape, current, digests)


def _scan_premise(db: _Db) -> str | None:
    """The premise of the scan that made the snapshot; `None` for a snapshot that holds no frame."""
    if not has_table(db, "frame"):
        return None
    stored = db.execute("SELECT json_extract(document,'$.premise') FROM frame").fetchone()
    return None if stored is None else str(stored[0] or "")


def read_unknowns(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    """Read a page of unknown results from the snapshot."""
    kind = text_arg(args, "kind", "")
    where = ("kind=?", (kind,)) if kind else ("1=1", ())
    stated = _scan_premise(db)
    # One shape with and without a frame: `frame` says whether an empty text is a stated premise.
    premise = {**untrusted_text(stated or ""), "frame": stated is not None}

    def shape(items: list[Row]) -> Row:
        return {
            "items": [item | {"reason": untrusted_text(str(item["reason"]))} for item in items],
            "scope_premise": premise,
        }

    return _page(db, root, args, snap, "gap", where, shape, current, digests)


def read_rules(
    db: _Db, root: Path, args: Row, snap: str, current: _Current, digests: _Digests = None
) -> Row:
    """Read the rules from the snapshot."""
    if not has_table(db, "rule_verdict"):
        raise ValueError("this snapshot holds no rule rows; scan again with a contract")
    stored = stored_verdict(db)
    if stored is None:
        raise ValueError(NO_VERDICT)
    view = _presentation(db, stored[0])
    return _page(
        db,
        root,
        args,
        snap,
        "rule_verdict",
        ("1=1", ()),
        lambda items: {"verdict": view, "items": with_causes(db, items)},
        current,
        digests,
    )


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
