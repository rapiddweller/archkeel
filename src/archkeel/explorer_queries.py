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
from .explorer_atlas import read_atlas
from .explorer_call_paths import code_projection, store_inventory
from .explorer_compare import store_definition_digests
from .explorer_elements import store_elements, store_symbols
from .explorer_engineering import read_engineering_review
from .explorer_files import store_files
from .explorer_finding import dict_list, is_sha256_text
from .explorer_hierarchy import ElementStatus, read_element_status
from .explorer_map import (
    SYSTEM_SCOPE,
    MapScopePages,
    aggregate_relations,
    call_scope,
    decorate_elements,
    map_project,
    map_search,
    map_view,
)
from .explorer_proposals import proposals
from .explorer_records import (
    ArtifactKind,
    containing_module,
    read_artifact,
    snapshot_identity,
    store_coverage,
    store_target_metadata,
    story_step,
    target_overview,
    unmeasured_nodes,
)
from .explorer_records import (
    ContractRevision as ContractRevision,
)
from .explorer_relation_publish import store_relations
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
from .explorer_verdict import (
    ANSWER_BYTES,
    VerdictRows,
    read_findings,
    read_rules,
    read_unknowns,
    read_verdict,
    store_verdict,
    verify_snapshot,
)
from .explorer_verification import (
    VerificationProjectionCache,
    grouped_findings,
    read_verification,
    read_windows,
)

_SCHEMA = (
    "CREATE TABLE element(id TEXT PRIMARY KEY,name TEXT,kind TEXT,parent TEXT,body TEXT)",
    "CREATE INDEX children_order ON element(parent,id)",
    # Each located finding looks up its module by name. Without this index each lookup scans.
    "CREATE INDEX element_by_name ON element(kind,name)",
    "CREATE TABLE relation(id TEXT PRIMARY KEY,source TEXT,target TEXT,kind TEXT,body TEXT)",
    "CREATE INDEX outbound ON relation(source,id)",
    "CREATE INDEX inbound ON relation(target,id)",
    "CREATE TABLE location(id TEXT PRIMARY KEY,path TEXT,line INTEGER,digest TEXT)",
    "CREATE TABLE analysis(root TEXT,coverage TEXT)",
)


Row = dict[str, object]


class _Operation(Enum):
    ATLAS = "atlas"
    ENGINEERING_REVIEW = "engineering_review"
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
    _Operation.VERDICT: read_verdict,
    _Operation.VERIFY: verify_snapshot,
    _Operation.FINDINGS: read_findings,
    _Operation.UNKNOWNS: read_unknowns,
    _Operation.RULES: read_rules,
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
        store_verdict(connection, verdict)
        store_coverage(connection, topology, root)
    else:
        if verdict is not None:
            raise ValueError("a target artifact cannot contain a verdict")
        store_target_metadata(
            connection, root, contract_revision, target_rules, target_declarations
        )
        connection.execute("CREATE TABLE declared_layers(body TEXT NOT NULL)")
        connection.executemany(
            "INSERT INTO declared_layers VALUES (?)", ((json.dumps(row),) for row in target_layers)
        )
    digests: dict[str, str | None] = {}

    def reference(name: str, line: int) -> str:
        if name not in digests:
            cached = file_digests.get(name) if file_digests is not None else None
            if is_sha256_text(cached):
                # Reuse the fingerprint digest instead of re-reading disk.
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

    def index_sites(
        record: Mapping[str, object], assessed: Mapping[str, str] | None = None
    ) -> None:
        for loc in dict_list(record.get("locations")):
            path, line = loc.get("path"), loc.get("line")
            if not isinstance(path, str) or type(line) is not int or line < 1:
                continue
            if assessed is not None:
                # A finding may cite files outside the scan. Use only its captured source digest.
                if not is_sha256_text(digest := assessed.get(path)):
                    continue
                digests[path] = digest
            reference(path, line)

    if topology.get("code_index"):
        topology = code_projection(topology)
    if verdict:
        # Windows and compiler-selected fields may have no import relation at their source.
        for finding in verdict.findings:
            if finding.canonical is not None:
                index_sites(finding.canonical, verdict.sources)
        for access in verdict.access_conformance:
            index_sites(access)
    store_elements(topology, element, reference)
    store_relations(
        connection, topology, store_symbols(connection, topology, element, reference), reference
    )
    if topology.get("code_index"):
        store_inventory(connection)
        store_files(connection, topology, file_digests)
        store_definition_digests(connection, root, file_digests or {})


def system_map_edges(db: sqlite3.Connection) -> Iterator[str]:
    """Encode the canonical system edges for the Store's publication transaction."""
    for edge in map_project(db, *SYSTEM_SCOPE).edges:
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
        artifact = read_artifact(db)
        is_target = artifact["kind"] is ArtifactKind.TARGET
        try:
            op = _Operation(operation)
        except ValueError:
            raise ValueError("unknown operation") from None
        if op is _Operation.ENGINEERING_REVIEW:
            return read_engineering_review(
                db,
                root,
                args,
                path.stem,
                current,
                digests,
                kind=artifact["kind"],
                coverage=json.loads(coverage) if coverage else {},
            )
        if op is _Operation.ATLAS:
            if is_target:
                return {"snapshot": path.stem, "status": "not_available", "reason": "no scan"}
            return {
                "snapshot": path.stem,
                **read_atlas(
                    db,
                    json.loads(coverage),
                    (verification_cache or VerificationProjectionCache()).get_or_load(path, db)[0],
                ),
            }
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
            return grouped_findings(db, root, args, path.stem, current, digests)
        if op is _Operation.VERIFICATION:
            return read_verification(
                db, root, args, path.stem, current, digests, path=path, cache=verification_cache
            )
        if op in _ANSWERS:
            return _ANSWERS[op](db, root, args, path.stem, current, digests)
        if op is _Operation.PROPOSALS:
            return dict(proposals(db, root, path.stem, current))
        result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}
        if op is _Operation.OVERVIEW:
            result["artifact"] = artifact
            result["identity"] = snapshot_identity(db, artifact)
            if is_target:
                target_overview(db, args, result)
        if op is _Operation.CONTAINING_MODULE:
            return result | {"module": containing_module(db, _text(args, "parent"))}
        if op is _Operation.WINDOWS:
            return read_windows(db, root, args, result, current, digests)
        if op is _Operation.MAP:
            parent = _text(args, "parent", "system")
            view = _text(args, "view", "components")
            focus = _text(args, "focus", "")
            stored = None
            if (parent, view, focus) == SYSTEM_SCOPE:
                stored = read_system_map(db)
            scene = map_view(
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
            return result | story_step(db, args)
        if op is _Operation.RELATIONS and "aggregate" in args:
            aggregate = aggregate_relations(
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
                where, params = map_search(db, _text(args, "text"), _text(args, "parent", ""))
        elif op is _Operation.RELATIONS:
            direction = _text(args, "direction", "both")
            elem = _text(args, "element")
            element_status = read_element_status(db, elem)
            result["element_status"] = element_status.value
            if args.get("scope") == "unlinked_calls":
                where, params = (
                    call_scope(db, elem) if element_status is ElementStatus.KNOWN else ("0", [])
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
            decorate_elements(db, items)
            if is_target:
                unmeasured_nodes(items)
        # One symbol row can hold 5 KB. A page by count alone was 230 KB for `search`.
        shown = len(items)
        while shown > 1 and len(json.dumps(items[:shown]).encode()) > ANSWER_BYTES:
            shown -= max(1, shown // 4)
        return result | {
            "items": items[:shown],
            "next_cursor": rows[shown - 1][0] if len(rows) > shown else None,
        }
