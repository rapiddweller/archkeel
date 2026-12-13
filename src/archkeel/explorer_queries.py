# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Indexed views of the topology emitted by the core."""

import hashlib
import json
import sqlite3
from collections.abc import Callable, Iterator, Mapping
from enum import Enum
from pathlib import Path

from .cli.core_words import readable
from .explorer.snapshot.store import SnapshotIdentity, open_snapshot, read_system_map
from .explorer_call_paths import code_projection, store_inventory
from .explorer_compare import store_definition_digests
from .explorer_elements import _elements, _symbols
from .explorer_files import store_files
from .explorer_finding import _dict_list, _is_sha256_text
from .explorer_hierarchy import _element_status, _ElementStatus
from .explorer_map import (
    _SYSTEM_SCOPE,
    MapScopePages,
    _aggregate_relations,
    _call_scope,
    _decorate_elements,
    _map_project,
    _map_search,
    _map_view,
)
from .explorer_proposals import proposals
from .explorer_records import (
    ArtifactKind,
    _artifact,
    _containing_module,
    _coverage,
    _identity,
    _story_step,
    _target_metadata,
    _target_overview,
    _unmeasured_nodes,
)
from .explorer_records import (
    ContractRevision as ContractRevision,
)
from .explorer_relation_publish import _relations
from .explorer_review import _relationship_review
from .explorer_source import (
    _Direction,
    _number,
    _relation_evidence,
    _source,
    _source_path,
    _text,
    location_reference,
)
from .explorer_verdict import VerdictRows, _findings, _rules, _store, _unknowns, _verdict, _verify
from .explorer_verification import (
    VerificationProjectionCache,
    _findings_grouped,
    _verification,
    _windows,
)

_SCHEMA = (
    "CREATE TABLE element(id TEXT PRIMARY KEY,name TEXT,kind TEXT,parent TEXT,body TEXT)",
    "CREATE INDEX children_order ON element(parent,id)",
    "CREATE TABLE relation(id TEXT PRIMARY KEY,source TEXT,target TEXT,kind TEXT,body TEXT)",
    "CREATE INDEX outbound ON relation(source,id)",
    "CREATE INDEX inbound ON relation(target,id)",
    "CREATE TABLE location(id TEXT PRIMARY KEY,path TEXT,line INTEGER,digest TEXT)",
    "CREATE TABLE analysis(root TEXT,coverage TEXT)",
)


Row = dict[str, object]


class _Operation(Enum):
    OVERVIEW = "overview"
    CHILDREN = "children"
    CONTAINING_MODULE = "containing_module"
    MAP = "map"
    SEARCH = "search"
    SOURCE = "source"
    EVIDENCE = "evidence"
    STORY = "story"
    RELATIONS = "relations"
    RELATIONSHIP_REVIEW = "relationship_review"
    PROPOSALS = "proposals"
    WINDOWS = "windows"
    VERIFICATION = "verification"
    VERDICT = "verdict"
    VERIFY = "verify"
    FINDINGS = "findings"
    UNKNOWNS = "unknowns"
    RULES = "rules"


_Answer = Callable[
    [sqlite3.Connection, Path, Row, str, SnapshotIdentity | None, Mapping[str, str] | None], Row
]
_ANSWERS: Mapping[_Operation, _Answer] = {
    _Operation.VERDICT: _verdict,
    _Operation.VERIFY: _verify,
    _Operation.FINDINGS: _findings,
    _Operation.UNKNOWNS: _unknowns,
    _Operation.RULES: _rules,
}


def populate(
    connection: sqlite3.Connection,
    topology: Row,
    root: Path,
    verdict: VerdictRows | None = None,
    *,
    file_digests: Mapping[str, str] | None = None,
    contract_revision: ContractRevision | None = None,
    target_layers: tuple[Row, ...] = (),
    target_rules: tuple[Row, ...] = (),
    target_declarations: Row | None = None,
) -> None:
    """Project the same scan as the report and retain its coverage and truncation."""
    if topology.get("version") != 1:
        raise ValueError("unsupported topology version")
    for statement in _SCHEMA:
        connection.execute(statement)
    if contract_revision is None:
        _store(connection, verdict)
        _coverage(connection, topology, root)
    else:
        if verdict is not None:
            raise ValueError("a target artifact cannot contain a verdict")
        _target_metadata(connection, root, contract_revision, target_rules, target_declarations)
        connection.execute("CREATE TABLE declared_layers(body TEXT NOT NULL)")
        connection.executemany(
            "INSERT INTO declared_layers VALUES (?)", ((json.dumps(row),) for row in target_layers)
        )
    digests: dict[str, str | None] = {}

    def reference(name: str, line: int) -> str:
        if name not in digests:
            cached = file_digests.get(name) if file_digests is not None else None
            if _is_sha256_text(cached):
                # Reuse the SHA-256 already computed by `_fingerprint` instead of re-reading disk.
                digests[name] = cached
            else:
                try:
                    with _source_path(root, name).open("rb") as stream:
                        digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
                except (OSError, ValueError):
                    digests[name] = None
        key = location_reference(name, line)
        connection.execute(
            "INSERT OR IGNORE INTO location VALUES (?,?,?,?)", (key, name, line, digests[name])
        )
        return key

    def element(key: str, name: str, kind: str, parent: str, row: Row) -> None:
        body = dict(row, id=key, name=name, kind=kind, parent=parent)
        connection.execute(
            "INSERT INTO element VALUES (?,?,?,?,?)", (key, name, kind, parent, json.dumps(body))
        )

    if topology.get("code_index"):
        topology = code_projection(topology)
    if verdict:
        # A compiler-selected field may have no import relation at its source.
        for access in verdict.access_conformance:
            for loc in _dict_list(access.get("locations")):
                if (
                    isinstance(path := loc.get("path"), str)
                    and type(line := loc.get("line")) is int
                ):
                    reference(path, line)
    _elements(topology, element, reference)
    _relations(connection, topology, _symbols(connection, topology, element, reference), reference)
    if topology.get("code_index"):
        store_inventory(connection)
        store_files(connection, topology, file_digests)
        store_definition_digests(connection, root, file_digests or {})


def system_map_edges(db: sqlite3.Connection) -> Iterator[str]:
    """Encode the canonical system edges for the Store's publication transaction."""
    for edge in _map_project(db, *_SYSTEM_SCOPE).edges:
        yield json.dumps(edge)


def query(
    path: Path,
    root: Path,
    operation: str,
    args: Row,
    *,
    current: SnapshotIdentity | None = None,
    digests: Mapping[str, str] | None = None,
    map_pages: MapScopePages | None = None,
    verification_cache: VerificationProjectionCache | None = None,
) -> Row:
    """Serve one bounded operation against an immutable published database.

    A Target has null coverage and null measured counts because it has no source collection.
    """
    with open_snapshot(path) as db:
        saved_root, coverage = db.execute("SELECT root,coverage FROM analysis").fetchone()
        if Path(saved_root) != root.resolve():
            raise ValueError("snapshot belongs to another repository")
        artifact = _artifact(db)
        is_target = artifact["kind"] is ArtifactKind.TARGET
        try:
            op = _Operation(operation)
        except ValueError:
            raise ValueError("unknown operation") from None
        if op is _Operation.RELATIONSHIP_REVIEW:
            return _relationship_review(
                db,
                root,
                args,
                path.stem,
                current,
                digests,
                kind=artifact["kind"].value,
                coverage=json.loads(coverage) if coverage else None,
            )
        if is_target and (op in _ANSWERS or op in {_Operation.WINDOWS, _Operation.VERIFICATION}):
            return {"snapshot": path.stem, "status": "not_available", "reason": "no verification"}
        if op is _Operation.FINDINGS and _text(args, "group_by", ""):
            return _findings_grouped(db, root, args, path.stem, current, digests)
        if op is _Operation.VERIFICATION:
            return _verification(
                db, root, args, path.stem, current, digests, path=path, cache=verification_cache
            )
        if op in _ANSWERS:
            return _ANSWERS[op](db, root, args, path.stem, current, digests)
        if op is _Operation.PROPOSALS:
            return dict(proposals(db, root, path.stem, current))
        result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}
        if op is _Operation.OVERVIEW:
            result["artifact"] = artifact
            result["identity"] = _identity(db, artifact)
            if is_target:
                _target_overview(db, args, result)
        if op is _Operation.CONTAINING_MODULE:
            return result | {"module": _containing_module(db, _text(args, "parent"))}
        if op is _Operation.WINDOWS:
            return _windows(db, root, args, result, current, digests)
        if op is _Operation.MAP:
            parent = _text(args, "parent", "system")
            view = _text(args, "view", "components")
            focus = _text(args, "focus", "")
            stored = None
            if (parent, view, focus) == _SYSTEM_SCOPE:
                stored = read_system_map(db)
            scene = _map_view(
                db,
                path.stem,
                parent,
                view,
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
                focus,
                map_pages,
                stored,
                measured=not is_target,
            )
            if (
                is_target
                and db.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_uml'"
                ).fetchone()
            ):
                # AD-3419: `declared_uml` is omittable only, so a contract with no UML omits it.
                uml = json.loads(db.execute("SELECT body FROM declared_uml").fetchone()[0])
                if uml is not None:
                    scene["declared_uml"] = uml
            if (
                is_target
                and db.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_hold'"
                ).fetchone()
            ):
                scene["declared_hold"] = [
                    json.loads(body) for (body,) in db.execute("SELECT body FROM declared_hold")
                ]
            return result | scene
        if op is _Operation.SOURCE:
            return {**result, **_source(db, root, args)}
        if op is _Operation.EVIDENCE:
            return result | _relation_evidence(db, args)
        if op is _Operation.STORY:
            return result | _story_step(db, args)
        if op is _Operation.RELATIONS and "aggregate" in args:
            aggregate = _aggregate_relations(
                db,
                _text(args, "aggregate"),
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
            )
            if is_target:
                aggregate.update(total=None, count=None)
            return result | aggregate
        if op in {_Operation.OVERVIEW, _Operation.CHILDREN}:
            where, params = "parent=?", [_text(args, "parent", "system")]
        elif op is _Operation.SEARCH:
            if "id" in args:
                where, params = "id=?", [_text(args, "id")]
            else:
                where, params = _map_search(db, _text(args, "text"), _text(args, "parent", ""))
        elif op is _Operation.RELATIONS:
            direction = _text(args, "direction", "both")
            elem = _text(args, "element")
            element_status = _element_status(db, elem)
            result["element_status"] = element_status.value
            if args.get("scope") == "unlinked_calls":
                where, params = (
                    _call_scope(db, elem) if element_status is _ElementStatus.KNOWN else ("0", [])
                )
                where = "kind='call' AND target IS NULL AND " + where
            else:
                try:
                    selected_direction = _Direction(direction)
                except ValueError:
                    raise ValueError("invalid direction") from None
                if selected_direction is _Direction.BOTH:
                    where, params = "(source=? OR target=?)", [elem, elem]
                else:
                    where = "target=?" if selected_direction is _Direction.INBOUND else "source=?"
                    params = [elem]
            if "kind" in args:
                where += " AND kind=?"
                params.append(_text(args, "kind"))
        else:
            raise ValueError("unknown operation")
        table = "relation" if op is _Operation.RELATIONS else "element"
        limit = _number(args, "limit", 50, 200)
        cursor = _text(args, "cursor", "")
        rows = db.execute(
            f"SELECT id,body FROM {table} WHERE {where} AND id>? ORDER BY id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
        items = [json.loads(r[1]) for r in rows[:limit]]
        if op is _Operation.RELATIONS:
            for item in items:
                for key, display_key in (
                    ("source_name", "source_display_name"),
                    ("target_name", "target_display_name"),
                ):
                    if isinstance(text := item.get(key), str):
                        item[display_key] = readable(text)
        else:
            _decorate_elements(db, items)
            if is_target:
                _unmeasured_nodes(items)
        return result | {
            "items": items,
            "next_cursor": rows[limit - 1][0] if len(rows) > limit else None,
        }
