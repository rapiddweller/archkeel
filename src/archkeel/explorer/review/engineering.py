# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rank published evidence for the same engineering review in Studio and MCP."""

from __future__ import annotations

import json
import sqlite3
from collections import Counter, OrderedDict
from collections.abc import Mapping, Sequence
from copy import deepcopy
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from threading import Lock
from typing import NamedTuple, NotRequired, TypedDict, TypeGuard

from ..map.nodes import Metric
from ..records.filters import (
    bool_arg,
    hide_test_paths,
    number_arg,
    require_component,
    require_rule,
    text_arg,
)
from ..records.locations import Row, indexed_location_reference
from ..records.pages import bounded, cursor_scope, fit_page, parse_cursor
from ..records.rows import ArtifactKind, has_table
from ..snapshot.store import SnapshotIdentity
from ..verification.finding import dict_list
from ..verification.verdict import finding_where, snapshot_freshness
from .atlas import AtlasProjection, AtlasReply, read_atlas
from .catalog import question_ids, question_kinds, read_catalog
from .contract_basis import contract_basis
from .identity import ReviewRevision


class EngineeringView(StrEnum):
    """Select one review unit. Only findings represent violations."""

    CATALOG = "catalog"
    CONTRACT = "contract"
    FINDINGS = "findings"
    COUPLING = "coupling"
    SURFACE = "surface"
    DEPENDENCIES = "dependencies"


class _File(TypedDict):
    path: str
    count: int
    rule: str
    cause: str | None
    status: str | None
    id: str | None
    line: int | None
    source: str
    target: str | None
    question_ids: list[str]
    source_reference: str | None
    module: NotRequired[str]


class _Coupling(Metric):
    path: str
    module: str
    part: str | None
    component: str | None


class _Surface(Metric):
    component: str


class _Pair(TypedDict):
    consumer: str
    provider: str
    count: int
    covered: int | None
    undecided: int | None


_Item = _File | _Coupling | _Surface | _Pair


def _is_file(item: _Item) -> TypeGuard[_File]:
    return "line" in item


def _sites(finding: Row) -> dict[str, int | None]:
    # Preserve the first site on each path. The same row can cite one file repeatedly.
    paths: dict[str, int | None] = {}
    for location in dict_list(finding.get("locations")):
        path, line = location.get("path"), location.get("line")
        if isinstance(path, str) and path:
            paths.setdefault(path, line if type(line) is int and line > 0 else None)
    if not paths and isinstance(at := finding.get("at"), str):
        # Older snapshots only publish the summary site.
        path, _, suffix = at.rpartition(":")
        if path and suffix.isdecimal() and int(suffix) > 0:
            paths[path] = int(suffix)
    return paths


def _files(
    db: sqlite3.Connection, rule: str, component: str, kinds: Mapping[str, str], question: str
) -> tuple[list[_File], int]:
    vcol = "body_json" if has_table(db, "snapshot_meta") else "body"
    condition, params = finding_where({"component": component, "rule": rule}, body_col=vcol)
    if question:
        condition += " AND rule IN (SELECT value FROM json_each(?))"
        params = (*params, json.dumps(list(kinds)))
    files: dict[str, _File] = {}
    unlocated = 0
    for name, body in db.execute(
        f"SELECT rule,{vcol} FROM violation WHERE {condition} ORDER BY id", params
    ):
        row = json.loads(body)
        paths = _sites(row)
        if not paths:
            unlocated += 1
        for path, line in paths.items():
            if path in files:
                files[path]["count"] += 1
                continue
            # The first stored finding represents the file. Other rows can have other rules.
            files[path] = _File(
                path=path,
                count=1,
                rule=name,
                cause=row.get("cause"),
                status=row.get("status"),
                id=row.get("id"),
                line=line,
                source=row.get("source") or row["subject"],
                target=row.get("target"),
                question_ids=question_ids(kinds[name]) if name in kinds else [],
                source_reference=None,
            )
    return sorted(files.values(), key=lambda row: (-row["count"], row["path"])), unlocated


def _measurements(
    atlas: AtlasProjection, selection: _Selection, verified: bool
) -> tuple[list[_Item], int | None]:
    view, component = selection.view, selection.component
    names = {c["id"]: c["id"].removeprefix("component:") for c in atlas.data["components"]}
    items: list[_Item] = []
    missing = 0
    if view is EngineeringView.COUPLING:
        for module in atlas.data["modules"]:
            owner = names.get(module["parent"])
            if component and component != owner:
                continue
            if (targets := module.get("import_targets")) is None:
                missing += 1
                continue
            items.append(
                _Coupling(
                    path=module["path"],
                    module=module["id"],
                    part=module["part"],
                    component=owner,
                    **targets,
                )
            )
    elif view is EngineeringView.SURFACE:
        for node in atlas.data["components"]:
            name = names[node["id"]]
            if component and component != name:
                continue
            if (interfaces := node.get("declared_interfaces")) is None:
                missing += 1
                continue
            items.append(_Surface(component=name, **interfaces))
    else:
        for route in atlas.data["currents"]:
            src, dst = names[route["source"]], names[route["target"]]
            if src == dst or (component and component not in (src, dst)):
                continue
            items.append(
                _Pair(
                    consumer=src,
                    provider=dst,
                    count=route["count"],
                    covered=route["covered"] if verified else None,
                    undecided=route["undecided"] if verified else None,
                )
            )
        return items, None
    return items, missing


def _checks(
    db: sqlite3.Connection, question: str, rule: str
) -> tuple[dict[str, str], dict[str, int]]:
    allowed = question_kinds(question) if question else ()
    kinds: dict[str, str] = {}
    counts: Counter[str] = Counter()
    if has_table(db, "rule_verdict"):
        rv_sql = (
            "SELECT id,kind,status FROM rule_verdict"
            if has_table(db, "snapshot_meta")
            else "SELECT id,json_extract(body,'$.kind'),json_extract(body,'$.status') "
            "FROM rule_verdict"
        )
        for key, kind, status in db.execute(rv_sql):
            if (rule and key != rule) or (question and kind not in allowed):
                continue
            kinds[key] = kind
            if status:
                counts[status] += 1
    return kinds, dict(counts)


class _Selection(NamedTuple):
    view: EngineeringView
    rule: str
    component: str
    question: str
    hide_tests: bool


@dataclass(frozen=True, slots=True)
class _Ranking:
    items: Sequence[_Item]
    unlocated: int | None = None
    missing: int | None = None
    counts: dict[str, int] | None = None


def _rank(
    db: sqlite3.Connection, atlas: AtlasProjection, selection: _Selection, verified: bool
) -> _Ranking | str:
    view = selection.view
    if view is EngineeringView.FINDINGS:
        rule, component, question = selection.rule, selection.component, selection.question
        kinds, counts = _checks(db, question, rule)
        if question and not kinds:
            return "no related check for this question"
        files, unlocated = _files(db, rule, component, kinds, question)
        return _Ranking(files, unlocated=unlocated, counts=counts)
    if (
        view in {EngineeringView.DEPENDENCIES, EngineeringView.SURFACE}
        and not atlas.data["components"]
    ):
        return "no component ownership"
    measures, missing = _measurements(atlas, selection, verified)
    # Atlas returns ordered IDs, which keep ties stable between pages.
    measures.sort(key=lambda item: -item["count"])
    return _Ranking(measures, missing=missing)


class EngineeringPages:
    """Keep the revision, Atlas and bounded rankings for one pinned snapshot."""

    def __init__(self) -> None:
        self._lock = Lock()
        self._revision: ReviewRevision | None = None
        self._atlas: dict[bool, AtlasProjection] = {}
        self._rankings: OrderedDict[_Selection, _Ranking] = OrderedDict()

    def revision(self, db: sqlite3.Connection) -> ReviewRevision:
        """Read only the three revision fields, once per snapshot."""
        with self._lock:
            if self._revision is None:
                self._revision = ReviewRevision.read(db)
            return self._revision

    def _projection(
        self, db: sqlite3.Connection, coverage: Row, hide_tests: bool
    ) -> AtlasProjection:
        # Called under the session's projection lock. No database connection is retained.
        if hide_tests not in self._atlas:
            self._atlas[hide_tests] = read_atlas(db, coverage)
        return self._atlas[hide_tests]

    def atlas(
        self,
        db: sqlite3.Connection,
        coverage: Row,
        published: Row | None,
        *,
        hide_tests: bool = False,
    ) -> AtlasReply:
        """Serve the Atlas operation from the same measurements used for review."""
        hidden = hide_test_paths(db) if hide_tests else 0
        with self._lock:
            atlas = self._projection(db, coverage, hide_tests)
        return atlas.reply(db, published, hidden_test_paths=hidden)

    def _ranking(
        self, db: sqlite3.Connection, coverage: Row, selection: _Selection, verified: bool
    ) -> tuple[AtlasProjection, _Ranking | str]:
        with self._lock:
            if selection.hide_tests and selection.hide_tests not in self._atlas:
                hide_test_paths(db)
            atlas = self._projection(db, coverage, selection.hide_tests)
            if selection in self._rankings:
                self._rankings.move_to_end(selection)
                return atlas, self._rankings[selection]
            result = _rank(db, atlas, selection, verified)
            if isinstance(result, _Ranking):
                self._rankings[selection] = result
                if len(self._rankings) > 4:
                    self._rankings.popitem(last=False)
            return atlas, result


def read_engineering_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    *,
    view: EngineeringView,
    kind: ArtifactKind,
    coverage: Row,
    pages: EngineeringPages | None = None,
) -> Row:
    """Return one ordered page. Cursors bind to the scan, unit and active filters."""
    if view is EngineeringView.CONTRACT:
        return contract_basis(db, root, args, snapshot, current, digests, kind)
    if text_arg(args, "section", ""):
        raise ValueError("section requires the contract view")
    if text_arg(args, "declaration", ""):
        raise ValueError("declaration requires the contract view")
    if view is EngineeringView.CATALOG:
        catalog = read_catalog(args, snapshot)
        if catalog["items"] and (selected := text_arg(args, "question", "")):
            catalog["check_status_counts"] = _checks(db, selected, "")[1]
        return catalog
    if text_arg(args, "principle", ""):
        raise ValueError("principle requires the catalog view")
    unavailable: Row = {"snapshot": snapshot, "status": "not_available"}
    if kind is ArtifactKind.TARGET:
        return unavailable | {"reason": "no scan"}
    verified = kind is ArtifactKind.VERIFICATION
    rule = text_arg(args, "rule", "")
    component = text_arg(args, "component", "")
    question = text_arg(args, "question", "")
    limit = number_arg(args, "limit", 8, 25)
    cursor = text_arg(args, "cursor", "")
    require_component(db, component)
    if view is EngineeringView.FINDINGS:
        if not verified:
            return unavailable | {"reason": "no verification"}
        require_rule(db, rule)
    elif rule or question:
        raise ValueError("rule and question filters require the findings view")
    selection = _Selection(view, rule, component, question, bool_arg(args, "hide_tests"))
    atlas, ranking = (pages or EngineeringPages())._ranking(db, coverage, selection, verified)
    if isinstance(ranking, str):
        return unavailable | {"reason": ranking}
    total = len(ranking.items)
    # Pinned clients can open a replacement under the same file name.
    identity_sql = (
        "SELECT built_at_head, evidence_key, contract_revision FROM snapshot_meta WHERE complete=1"
        if has_table(db, "snapshot_meta")
        else "SELECT revision,source,contract FROM snapshot"
    )
    identity = tuple(db.execute(identity_sql).fetchone())
    scope = cursor_scope(snapshot, "engineering_review", identity, *selection)
    start = parse_cursor(cursor, scope, total, "engineering review")
    # Keep mutable replies and source lookups confined to this page.
    page = deepcopy(ranking.items[start : start + limit])
    for item in page:
        if not _is_file(item):
            continue
        if owner := atlas.unique_modules.get(item["path"]):
            item["module"] = owner
        if item["line"] is not None:
            item["source_reference"] = indexed_location_reference(db, item["path"], item["line"])
    metadata: Row = {
        "snapshot": snapshot,
        "view": view,
        "verified": verified,
        "partial_scope": atlas.data["partial_scope"],
        "capped_evidence": atlas.data["capped_evidence"],
        "freshness": snapshot_freshness(db, root, current, digests)["freshness"],
        "unlocated": ranking.unlocated,
        "unavailable": ranking.missing,
        "total": total,
    }

    if ranking.counts is not None:
        metadata["check_status_counts"] = ranking.counts.copy()

    def render(shown: int) -> Row:
        end = start + shown
        return metadata | {
            "items": page[:shown],
            "truncated": end < total,
            "next_cursor": f"{scope}:{end}" if end < total else None,
        }

    return bounded(fit_page(render, len(page)))
