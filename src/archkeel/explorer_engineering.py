# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rank published evidence for the same engineering review in Studio and MCP."""

from __future__ import annotations

import json
import sqlite3
from collections import Counter
from collections.abc import Mapping, Sequence
from enum import StrEnum
from pathlib import Path
from typing import NotRequired, TypedDict

from .explorer.snapshot.store import SnapshotIdentity
from .explorer_atlas import AtlasReply, read_atlas
from .explorer_catalog import question_ids, question_kinds, read_catalog
from .explorer_filters import require_component, require_rule
from .explorer_finding import cursor_scope, dict_list, parse_cursor
from .explorer_map_nodes import Metric
from .explorer_records import ArtifactKind
from .explorer_source import Row, _number, _text, indexed_location_reference
from .explorer_verdict import bounded, finding_where, has_table, snapshot_freshness
from .explorer_verification import _shrink_to_budget


class EngineeringView(StrEnum):
    """Select one review unit. Only findings represent violations."""

    CATALOG = "catalog"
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
    condition, params = finding_where({"component": component, "rule": rule})
    if question:
        condition += " AND rule IN (SELECT value FROM json_each(?))"
        params = (*params, json.dumps(list(kinds)))
    files: dict[str, _File] = {}
    unlocated = 0
    for name, body in db.execute(
        f"SELECT rule,body FROM violation WHERE {condition} ORDER BY id", params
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
    atlas: AtlasReply, view: EngineeringView, component: str, verified: bool
) -> tuple[list[_Item], int | None]:
    names = {c["id"]: c["id"].removeprefix("component:") for c in atlas["components"]}
    items: list[_Item] = []
    missing = 0
    if view is EngineeringView.COUPLING:
        for module in atlas["modules"]:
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
        for node in atlas["components"]:
            name = names[node["id"]]
            if component and component != name:
                continue
            if (interfaces := node.get("declared_interfaces")) is None:
                missing += 1
                continue
            items.append(_Surface(component=name, **interfaces))
    else:
        for route in atlas["currents"]:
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
        for key, kind, status in db.execute(
            "SELECT id,json_extract(body,'$.kind'),json_extract(body,'$.status') FROM rule_verdict"
        ):
            if (rule and key != rule) or (question and kind not in allowed):
                continue
            kinds[key] = kind
            if status:
                counts[status] += 1
    return kinds, dict(counts)


def read_engineering_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    *,
    kind: ArtifactKind,
    coverage: Row,
) -> Row:
    """Return one ordered page. Cursors bind to the scan, unit and active filters."""
    if (expected := _text(args, "snapshot", "")) and expected != snapshot:
        raise ValueError("engineering review snapshot changed")
    view = EngineeringView(_text(args, "view", EngineeringView.FINDINGS))
    if view is EngineeringView.CATALOG:
        catalog = read_catalog(args, snapshot)
        if catalog["items"] and (selected := _text(args, "question", "")):
            catalog["check_status_counts"] = _checks(db, selected, "")[1]
        return catalog
    if _text(args, "principle", ""):
        raise ValueError("principle requires the catalog view")
    unavailable: Row = {"snapshot": snapshot, "status": "not_available"}
    if kind is ArtifactKind.TARGET:
        return unavailable | {"reason": "no scan"}
    verified = kind is ArtifactKind.VERIFICATION
    rule = _text(args, "rule", "")
    component = _text(args, "component", "")
    question = _text(args, "question", "")
    limit = _number(args, "limit", 8, 25)
    cursor = _text(args, "cursor", "")
    require_component(db, component)
    unlocated = missing = None
    items: Sequence[_Item]
    files: list[_File] = []
    # The published totals are not needed here. Avoid loading the full verification document.
    atlas = read_atlas(db, coverage, None)
    if view is EngineeringView.FINDINGS:
        if not verified:
            return unavailable | {"reason": "no verification"}
        require_rule(db, rule)
        kinds, counts = _checks(db, question, rule)
        if question and not kinds:
            return unavailable | {"reason": "no related check for this question"}
        files, unlocated = _files(db, rule, component, kinds, question)
        items = files
    else:
        if rule or question:
            raise ValueError("rule and question filters require the findings view")
        if (
            view in {EngineeringView.DEPENDENCIES, EngineeringView.SURFACE}
            and not atlas["components"]
        ):
            return unavailable | {"reason": "no component ownership"}
        measures, missing = _measurements(atlas, view, component, verified)
        # Atlas returns ordered IDs, which keep ties stable between pages.
        items = sorted(measures, key=lambda item: -item["count"])
    total = len(items)
    scope = cursor_scope(snapshot, "engineering_review", view, rule, component, question)
    start = parse_cursor(cursor, scope, total, "engineering review")
    page = items[start : start + limit]
    if files:
        # A file shared across system parts cannot identify one module.
        unique: dict[str, str | None] = {}
        for module in atlas["modules"]:
            path = module["path"]
            unique[path] = None if path in unique else module["id"]
        for item in files[start : start + limit]:
            if owner := unique.get(item["path"]):
                item["module"] = owner
            if item["line"] is not None:
                item["source_reference"] = indexed_location_reference(
                    db, item["path"], item["line"]
                )
    metadata: Row = {
        "snapshot": snapshot,
        "view": view,
        "verified": verified,
        "partial_scope": atlas["partial_scope"],
        "capped_evidence": atlas["capped_evidence"],
        "freshness": snapshot_freshness(db, root, current, digests)["freshness"],
        "unlocated": unlocated,
        "unavailable": missing,
        "total": total,
    }

    if view is EngineeringView.FINDINGS:
        metadata["check_status_counts"] = counts

    def render(shown: int) -> Row:
        end = start + shown
        return metadata | {
            "items": page[:shown],
            "truncated": end < total,
            "next_cursor": f"{scope}:{end}" if end < total else None,
        }

    return bounded(_shrink_to_budget(render, len(page)))
