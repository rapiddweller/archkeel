# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Indexed read operations over immutable Explorer SQLite snapshots."""

import json
import sqlite3
from collections.abc import Callable, Mapping
from contextlib import nullcontext
from enum import Enum
from pathlib import Path

from ...delivery.words import readable
from ..map.hierarchy import ElementStatus, read_element_status
from ..map.nodes import (
    ELEMENT_COLS,
    ELEMENT_FROM,
    RELATION_COLS,
    MapView,
    attach_relation_evidence,
    map_edge_row,
    map_node_row,
)
from ..map.views import (
    MapScopePages,
    aggregate_relations,
    call_scope,
    decorate_elements,
    map_search,
    map_view,
)
from ..records.filters import bool_arg, hide_test_paths, number_arg, text_arg
from ..records.locations import (
    Direction,
    Row,
    relation_evidence,
    source_excerpt,
)
from ..records.pages import ANSWER_BYTES, cursor_scope
from ..records.rows import (
    ArtifactKind,
    containing_module,
    read_artifact,
    snapshot_identity,
    story_step,
    target_overview,
    unmeasured_nodes,
)
from ..review.engineering import EngineeringView, read_engineering_review
from ..review.relationships import relationship_review
from ..snapshot.core_explorer_identity import FingerprintResult, unpack_fingerprint
from ..snapshot.store import SnapshotIdentity, open_code_store, open_snapshot, read_system_map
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
    verify_snapshot,
)
from .projections import ProjectionCache, SnapshotProjections, attach_declarations, read_coverage
from .proposals import proposals

_SYSTEM_SCOPE = ("system", MapView.COMPONENTS, "")


def _base_store_layers() -> dict[str, object]:
    """Fresh copy describing Base-layer presence without colliding with Target `layers`."""
    return {"present": ["base"], "code": "not_requested", "code_error": None}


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


def _checked(answer: Row, checked_at: str | None) -> Row:
    return answer | _metadata(checked_at if "freshness" in answer else None)


def _metadata(checked_at: str | None) -> Row:
    fields: Row = {"store_layers": _base_store_layers()}
    if checked_at is not None:
        fields["freshness_checked_at"] = checked_at
    return fields


def _hydrate_relations(db: sqlite3.Connection, items: list[dict[str, object]]) -> None:
    attach_relation_evidence(db, items)
    for item in items:
        for key, display_key in (
            ("source_name", "source_display_name"),
            ("target_name", "target_display_name"),
        ):
            if isinstance(text := item.get(key), str):
                item[display_key] = readable(text)


def _caller_lines(db: sqlite3.Connection, root: Path, sites: Mapping[str, int]) -> Row:
    """Share one checked store and per-page file digest cache. An edit loses only its file."""
    texts: Row = {}
    if not sites:
        return texts
    checked_files: dict[tuple[str, str], tuple[dict[int, tuple[str, bool]], int] | str] = {}
    location_cache: dict[str, tuple[str, int, str | None] | None] = {}
    cache_lines = frozenset(sites.values())
    for reference, line in sites.items():
        try:
            excerpt = source_excerpt(
                db,
                root,
                {"reference": reference, "start": line, "limit": 1},
                include_code=True,
                checked_files=checked_files,
                cache_lines=cache_lines,
                location_cache=location_cache,
                batch_refs=sites.keys(),
            )
        except ValueError:
            continue
        if excerpt["line"] == line and excerpt["lines"]:
            texts[reference] = excerpt["lines"][0]
    return texts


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
    code_path: Path | None = None,
    code_lines: Mapping[str, int] | None = None,
    connection: sqlite3.Connection | None = None,
) -> Row:
    """Serve one bounded operation against an immutable published Base store."""
    if "snapshot" in args and text_arg(args, "snapshot") != path.stem:
        raise ValueError("snapshot changed; refresh the evidence")
    if code_path is not None and operation != _Operation.SOURCE.value:
        raise ValueError("only source excerpts accept a Code store")
    store = (
        nullcontext(connection)
        if connection is not None and code_path is not None and code_lines is not None
        else (open_snapshot(path) if code_path is None else open_code_store(path, code_path))
    )
    with store as db:
        meta_row = db.execute("SELECT root FROM snapshot_meta WHERE complete=1").fetchone()
        if meta_row is None or Path(str(meta_row[0])) != root.resolve():
            raise ValueError("snapshot belongs to another repository")
        if code_lines is not None:
            if code_path is None:
                raise ValueError("caller lines require a code store")
            return _caller_lines(db, root, code_lines)
        artifact = read_artifact(db)
        is_target = artifact["kind"] is ArtifactKind.TARGET
        coverage = read_coverage(db)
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
                coverage=coverage or {},
                pages=projections.engineering,
            )
            return _checked(answer, checked_at)
        if op is _Operation.ATLAS:
            if is_target:
                return {
                    "snapshot": path.stem,
                    "status": "not_available",
                    "reason": "no scan",
                }
            return {
                "snapshot": path.stem,
                "store_layers": _base_store_layers(),
                **projections.engineering.atlas(
                    db,
                    coverage or {},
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
        # A later page states no freshness: the query of its first page made the check.
        later = op is _Operation.VERIFICATION and bool(text_arg(args, "cursor", ""))
        if fingerprint and op in fresh_ops and not later:
            current, digests, checked_at = unpack_fingerprint(fingerprint, include_checked_at=True)
        if op is _Operation.RELATIONSHIP_REVIEW:
            metadata = _metadata(checked_at)
            # In a nonempty object the comma and space replace the two braces.
            answer = relationship_review(
                db,
                root,
                args,
                path.stem,
                current,
                digests,
                kind=artifact["kind"].value,
                coverage=coverage,
                pages=projections.engineering,
                budget=ANSWER_BYTES - len(json.dumps(metadata).encode()),
            )
            return answer | metadata
        if is_target and (op in _ANSWERS or op in {_Operation.WINDOWS, _Operation.VERIFICATION}):
            return {
                "snapshot": path.stem,
                "status": "not_available",
                "reason": "no verification",
            }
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
        result: Row = {
            "snapshot": path.stem,
            "coverage": coverage,
            "store_layers": _base_store_layers(),
        }
        if op is _Operation.OVERVIEW:
            result["artifact"] = artifact
            result["identity"] = projections.identity(lambda: snapshot_identity(db, artifact))
            if is_target:
                target_overview(db, args, result)
        if op is _Operation.CONTAINING_MODULE:
            return {
                "snapshot": path.stem,
                "coverage": coverage,
                "module": containing_module(db, text_arg(args, "parent")),
            }
        if op is _Operation.WINDOWS:
            if checked_at is not None:
                result["freshness_checked_at"] = checked_at
            return read_windows(db, root, args, result, path.stem, current, digests)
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
                uml_row = db.execute("SELECT body_json FROM declared_uml LIMIT 1").fetchone()
                if uml_row is not None and uml_row[0]:
                    uml = json.loads(uml_row[0])
                    if uml is not None:
                        scene["declared_uml"] = uml
                holds = [
                    json.loads(body)
                    for (body,) in db.execute("SELECT body_json FROM declared_hold ORDER BY seq")
                    if body
                ]
                if holds:
                    scene["declared_hold"] = holds
            return {"snapshot": path.stem, "coverage": coverage} | scene
        if op is _Operation.SOURCE:
            return {**result, **source_excerpt(db, root, args, include_code=code_path is not None)}
        if op is _Operation.EVIDENCE:
            ev_reply = relation_evidence(db, args)
            if isinstance(rel := ev_reply.get("relation"), dict):
                paged_ev = rel.pop("evidence", [])
                _hydrate_relations(db, [rel])
                rel["evidence"] = paged_ev
            return result | ev_reply
        if op is _Operation.STORY:
            step = story_step(db, args)
            if isinstance(step_items := step.get("items"), list) and step_items:
                _hydrate_relations(db, step_items)
            return result | step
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
            elif isinstance(agg_items := aggregate.get("items"), list):
                attach_declarations(db, agg_items)
            return result | aggregate
        return _paged_records(db, op, args, result, path.stem, is_target, hide_tests)


def _paged_records(
    db: sqlite3.Connection,
    op: _Operation,
    args: Row,
    result: Row,
    stem: str,
    is_target: bool,
    hide_tests: bool,
) -> Row:
    if op in {_Operation.OVERVIEW, _Operation.CHILDREN}:
        where, params = "e.parent=?", [text_arg(args, "parent", "system")]
    elif op is _Operation.SEARCH:
        if "id" in args:
            where, params = "e.id=?", [text_arg(args, "id")]
        else:
            raw_where, params = map_search(db, text_arg(args, "text"), text_arg(args, "parent", ""))
            where = raw_where.replace("id IN", "e.id IN")
    elif op is _Operation.RELATIONS:
        direction = text_arg(args, "direction", "both")
        elem = text_arg(args, "element")
        element_status = read_element_status(db, elem)
        result["element_status"] = element_status.value
        if args.get("scope") == "unlinked_calls":
            raw_where, params = (
                call_scope(db, elem) if element_status is ElementStatus.KNOWN else ("0", [])
            )
            where = "r.kind='call' AND r.target IS NULL AND " + raw_where.replace(
                "source IN", "r.source IN"
            )
        else:
            try:
                selected_direction = Direction(direction)
            except ValueError:
                raise ValueError("invalid direction") from None
            if selected_direction is Direction.BOTH:
                where, params = "(r.source=? OR r.target=?)", [elem, elem]
            else:
                where = "r.target=?" if selected_direction is Direction.INBOUND else "r.source=?"
                params = [elem]
        if "kind" in args:
            where += " AND r.kind=?"
            params.append(text_arg(args, "kind"))
    else:
        raise ValueError("unknown operation")
    limit = number_arg(args, "limit", 50, 200)
    cursor = text_arg(args, "cursor", "")
    prefix = ""
    if op is _Operation.SEARCH and "id" not in args:
        term = text_arg(args, "text")
        identity = tuple(
            db.execute(
                "SELECT built_at_head, evidence_key, decision_key "
                "FROM snapshot_meta WHERE complete=1"
            ).fetchone()
        )
        prefix = cursor_scope(stem, op.value, identity, term, args.get("parent"), hide_tests) + ":"
        if cursor:
            if not cursor.startswith(prefix) or cursor == prefix:
                raise ValueError("stale or invalid search cursor")
            cursor = cursor[len(prefix) :]
        rows = db.execute(
            "WITH ranked AS NOT MATERIALIZED ("
            "SELECT e.id, CASE WHEN e.name=? OR json_extract(e.body,'$.display_name')=? "
            "THEN 0 WHEN lower(e.name)=lower(?) OR "
            "lower(json_extract(e.body,'$.display_name'))=lower(?) THEN 1 ELSE 2 END "
            f"AS priority FROM element e WHERE {where}) "
            f"SELECT {ELEMENT_COLS} FROM ranked rk "
            "JOIN element e ON e.id=rk.id "
            "LEFT JOIN location l ON l.loc_id=e.source_loc_id "
            "WHERE ?='' OR (rk.priority,rk.id) >= "
            "((SELECT priority FROM ranked WHERE id=?),?) "
            "ORDER BY rk.priority,rk.id LIMIT ?",
            (term, term, term, term, *params, cursor, cursor, cursor, limit + 1 + bool(cursor)),
        ).fetchall()
        if cursor:
            if not rows or str(rows[0][0]) != cursor:
                raise ValueError("stale or invalid search cursor")
            rows = rows[1:]
    elif op is _Operation.RELATIONS:
        rows = db.execute(
            f"SELECT {RELATION_COLS} FROM relation r "
            f"WHERE {where} AND r.id>? ORDER BY r.id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
    else:
        rows = db.execute(
            f"SELECT {ELEMENT_COLS} FROM {ELEMENT_FROM} "
            f"WHERE {where} AND e.id>? ORDER BY e.id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
    if op is _Operation.RELATIONS:
        items: list[dict[str, object]] = [map_edge_row(row) for row in rows[:limit]]
        _hydrate_relations(db, items)
        attach_declarations(db, items)
    else:
        nodes = [map_node_row(row) for row in rows[:limit]]
        decorate_elements(db, nodes)
        if is_target:
            unmeasured_nodes(nodes)  # type: ignore[arg-type]
        items = nodes  # type: ignore[assignment]
    shown = len(items)
    while shown > 1 and len(json.dumps(items[:shown]).encode()) > ANSWER_BYTES:
        shown -= max(1, shown // 4)
    return result | {
        "items": items[:shown],
        "next_cursor": prefix + str(rows[shown - 1][0]) if len(rows) > shown else None,
    }
