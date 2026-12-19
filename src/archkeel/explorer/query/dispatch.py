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

from ...delivery.words import readable
from ..map.elements import store_elements, store_symbols
from ..map.hierarchy import ElementStatus, read_element_status
from ..map.nodes import MapView
from ..map.relation_publish import store_relations
from ..map.views import (
    MapScopePages,
    aggregate_relations,
    call_scope,
    decorate_elements,
    map_project,
    map_search,
    map_view,
)
from ..records.coverage import store_coverage
from ..records.filters import bool_arg, hide_test_paths, number_arg, text_arg
from ..records.locations import (
    Direction,
    Row,
    location_reference,
    relation_evidence,
    source_excerpt,
    source_path,
)
from ..records.pages import ANSWER_BYTES, cursor_scope
from ..records.rows import (
    ArtifactKind,
    ContractRevision,
    containing_module,
    read_artifact,
    snapshot_identity,
    store_target_metadata,
    story_step,
    target_overview,
    unmeasured_nodes,
)
from ..review.engineering import EngineeringView, read_engineering_review
from ..review.relationships import relationship_review
from ..snapshot.core_explorer_identity import FingerprintResult, unpack_fingerprint
from ..snapshot.store import SnapshotIdentity, open_snapshot, read_system_map
from ..source.call_paths import code_projection, store_inventory
from ..source.compare import store_definition_digests
from ..source.files import store_files
from ..verification.finding import VerdictRows, dict_list, is_sha256_text
from ..verification.limitations import read_limitations
from ..verification.results import (
    grouped_findings,
    read_verification,
    read_windows,
)
from ..verification.verdict import (
    read_findings,
    read_rules,
    read_unknowns,
    read_verdict,
    store_verdict,
    verify_snapshot,
)
from .projections import ProjectionCache, SnapshotProjections
from .proposals import proposals
from .slim import (
    apply_target_declarations,
    attach_store_layers,
    fetch_page_rows,
    format_relation_display_names,
    open_analysis_context,
    read_cursor_identity,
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


_SYSTEM_SCOPE = ("system", MapView.COMPONENTS, "")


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
    LIMITATIONS = "limitations"
    RULES = "rules"


_ANSWERS: Mapping[
    _Operation,
    Callable[
        [sqlite3.Connection, Path, Row, str, SnapshotIdentity | None, Mapping[str, str] | None], Row
    ],
] = {
    _Operation.VERDICT: read_verdict,
    _Operation.VERIFY: verify_snapshot,
    _Operation.FINDINGS: read_findings,
    _Operation.UNKNOWNS: read_unknowns,
    _Operation.LIMITATIONS: read_limitations,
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
                    with source_path(root, name).open("rb") as stream:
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
    for edge in map_project(db, *_SYSTEM_SCOPE).edges:
        yield json.dumps(edge)


def _checked(answer: Row, checked_at: str | None) -> Row:
    if checked_at is None or "freshness" not in answer:
        return answer
    return answer | {"freshness_checked_at": checked_at}


def query(
    path: Path,
    root: Path,
    operation: str,
    args: Row,
    *,
    current: SnapshotIdentity | None = None,
    digests: Mapping[str, str] | None = None,
    fingerprint: Callable[[], FingerprintResult] | None = None,
    map_pages: MapScopePages | None = None,
    verification_cache: ProjectionCache | None = None,
) -> Row:
    """Serve one bounded operation against an immutable published database.

    A Target has null coverage and null measured counts because it has no source collection.
    """
    if "snapshot" in args and text_arg(args, "snapshot") != path.stem:
        raise ValueError("snapshot changed; refresh the evidence")
    with open_snapshot(path) as db:
        slim, coverage = open_analysis_context(db, root)
        out = _dispatch(
            db,
            path,
            root,
            operation,
            args,
            coverage,
            slim=slim,
            current=current,
            digests=digests,
            fingerprint=fingerprint,
            map_pages=map_pages,
            verification_cache=verification_cache,
        )
        return attach_store_layers(out, slim=slim)


def _dispatch(
    db: sqlite3.Connection,
    path: Path,
    root: Path,
    operation: str,
    args: Row,
    coverage: str | None,
    *,
    slim: bool,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    fingerprint: Callable[[], FingerprintResult] | None,
    map_pages: MapScopePages | None,
    verification_cache: ProjectionCache | None,
) -> Row:
    if True:
        artifact = read_artifact(db)
        is_target = artifact["kind"] is ArtifactKind.TARGET
        try:
            op = _Operation(operation)
        except ValueError:
            raise ValueError("unknown operation") from None
        hide_tests = bool_arg(args, "hide_tests")
        if hide_tests and artifact["kind"] is not ArtifactKind.DISCOVERY:
            raise ValueError("Test path filtering requires Discovery")
        if hide_tests and op is _Operation.SEARCH:
            hide_test_paths(db)
        if op in (
            _Operation.ENGINEERING_REVIEW,
            _Operation.RELATIONSHIP_REVIEW,
            _Operation.ATLAS,
            _Operation.VERIFICATION,
            _Operation.OVERVIEW,
        ):
            projections = (
                verification_cache.for_snapshot(path)
                if verification_cache
                else SnapshotProjections()
            )
        if op is _Operation.ENGINEERING_REVIEW:
            review_view = EngineeringView(text_arg(args, "view", EngineeringView.FINDINGS))
            checked_at: str | None = None
            if fingerprint and review_view is not EngineeringView.CATALOG:
                current, digests, checked_at = unpack_fingerprint(
                    fingerprint, include_checked_at=True
                )
            answer = read_engineering_review(
                db,
                root,
                args,
                path.stem,
                current,
                digests,
                view=review_view,
                kind=artifact["kind"],
                coverage=json.loads(coverage) if coverage else {},
                pages=projections.engineering,
            )
            return _checked(answer, checked_at)
        if op is _Operation.ATLAS:
            if is_target:
                return {"snapshot": path.stem, "status": "not_available", "reason": "no scan"}
            return {
                "snapshot": path.stem,
                **projections.engineering.atlas(
                    db,
                    json.loads(coverage) if coverage else {},
                    projections.verification(db).published
                    if artifact["kind"] is ArtifactKind.VERIFICATION
                    else None,
                    hide_tests=hide_tests,
                ),
            }
        checked_at = None
        fresh_ops = _ANSWERS.keys() | {
            _Operation.RELATIONSHIP_REVIEW,
            _Operation.VERIFICATION,
            _Operation.PROPOSALS,
            _Operation.WINDOWS,
        }
        if fingerprint and op in fresh_ops:
            current, digests, checked_at = unpack_fingerprint(fingerprint, include_checked_at=True)
        if op is _Operation.RELATIONSHIP_REVIEW:
            answer = relationship_review(
                db,
                root,
                args,
                path.stem,
                current,
                digests,
                kind=artifact["kind"].value,
                coverage=json.loads(coverage) if coverage else None,
                pages=projections.engineering,
            )
            return _checked(answer, checked_at)
        if is_target and (op in _ANSWERS or op in {_Operation.WINDOWS, _Operation.VERIFICATION}):
            return {"snapshot": path.stem, "status": "not_available", "reason": "no verification"}
        fresh_args = (db, root, args, path.stem, current, digests)
        if op is _Operation.FINDINGS and text_arg(args, "group_by", ""):
            return _checked(grouped_findings(*fresh_args), checked_at)
        if op is _Operation.VERIFICATION:
            proj = projections.verification(db)
            return _checked(read_verification(*fresh_args, projection=proj), checked_at)
        if op in _ANSWERS:
            return _checked(_ANSWERS[op](*fresh_args), checked_at)
        if op is _Operation.PROPOSALS:
            return dict(proposals(db, root, path.stem, current))
        result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}
        if op is _Operation.OVERVIEW:
            result.update(
                artifact=artifact,
                identity=projections.identity(lambda: snapshot_identity(db, artifact)),
            )
            if is_target:
                target_overview(db, args, result)
        if op is _Operation.CONTAINING_MODULE:
            return result | {"module": containing_module(db, text_arg(args, "parent"))}
        if op is _Operation.WINDOWS:
            answer = read_windows(db, root, args, result, path.stem, current, digests)
            return _checked(answer, checked_at)
        if op is _Operation.MAP:
            parent = text_arg(args, "parent", _SYSTEM_SCOPE[0])
            view = text_arg(args, "view", _SYSTEM_SCOPE[1])
            focus = text_arg(args, "focus", _SYSTEM_SCOPE[2])
            stored = None
            if not hide_tests and (parent, view, focus) == _SYSTEM_SCOPE:
                stored = read_system_map(db)
            scene = map_view(
                db,
                path.stem,
                parent,
                view,
                text_arg(args, "cursor", ""),
                number_arg(args, "limit", 50, 200),
                focus,
                map_pages,
                stored,
                measured=not is_target,
                hide_tests=hide_tests,
            )
            if is_target:
                apply_target_declarations(db, scene, slim=slim)
            return result | scene
        if op is _Operation.SOURCE:
            return {**result, **source_excerpt(db, root, args)}
        if op is _Operation.EVIDENCE:
            return result | relation_evidence(db, args)
        if op is _Operation.STORY:
            return result | story_step(db, args)
        if op is _Operation.RELATIONS and "aggregate" in args:
            aggregate = aggregate_relations(
                db,
                text_arg(args, "aggregate"),
                text_arg(args, "cursor", ""),
                number_arg(args, "limit", 50, 200),
                discovery=artifact["kind"] is ArtifactKind.DISCOVERY,
            )
            if is_target:
                aggregate.update(total=None, count=None)
            return result | aggregate
        if op in {_Operation.OVERVIEW, _Operation.CHILDREN}:
            where, params = "parent=?", [text_arg(args, "parent", "system")]
        elif op is _Operation.SEARCH:
            if "id" in args:
                where, params = "id=?", [text_arg(args, "id")]
            else:
                where, params = map_search(db, text_arg(args, "text"), text_arg(args, "parent", ""))
        elif op is _Operation.RELATIONS:
            elem = text_arg(args, "element")
            element_status = read_element_status(db, elem)
            result["element_status"] = element_status.value
            if args.get("scope") == "unlinked_calls":
                scope_w, params = (
                    call_scope(db, elem) if element_status is ElementStatus.KNOWN else ("0", [])
                )
                where = "kind='call' AND target IS NULL AND " + scope_w
            else:
                try:
                    sel = Direction(text_arg(args, "direction", "both"))
                except ValueError:
                    raise ValueError("invalid direction") from None
                where, params = (
                    ("(source=? OR target=?)", [elem, elem])
                    if sel is Direction.BOTH
                    else ("target=?" if sel is Direction.INBOUND else "source=?", [elem])
                )
            if "kind" in args:
                where, params = where + " AND kind=?", [*params, text_arg(args, "kind")]
        else:
            raise ValueError("unknown operation")
        table = "relation" if op is _Operation.RELATIONS else "element"
        limit = number_arg(args, "limit", 50, 200)
        cursor = text_arg(args, "cursor", "")
        prefix = ""
        search_term: str | None = None
        if op is _Operation.SEARCH and "id" not in args:
            search_term = text_arg(args, "text")
            identity = read_cursor_identity(db, slim=slim)
            prefix = (
                cursor_scope(
                    path.stem, op.value, identity, search_term, args.get("parent"), hide_tests
                )
                + ":"
            )
            if cursor:
                if not cursor.startswith(prefix) or cursor == prefix:
                    raise ValueError("stale or invalid search cursor")
                cursor = cursor[len(prefix) :]
        items, row_ids = fetch_page_rows(
            db, table, where, params, cursor, limit, slim=slim, search_term=search_term
        )
        rows = [(rid,) for rid in row_ids]
        if op is _Operation.RELATIONS:
            format_relation_display_names(items, readable)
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
            "next_cursor": prefix + rows[shown - 1][0] if len(rows) > shown else None,
        }
