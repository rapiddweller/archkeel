# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read bounded, evidenced paths from the Explorer's published call graph."""

from __future__ import annotations

import json
import sqlite3
from collections import deque
from collections.abc import Iterable, Iterator
from dataclasses import dataclass

from .explorer_records import _endpoint, _object, _records, _strings
from .explorer_source import _number, _text

Row = dict[str, object]
_Ranges = tuple[tuple[int, int], ...]
_MAX_EDGES = 10000
_MEASURED = "measured"
_HTTP = "http"
_RESOLVED = "resolved"
_PATH_BUDGET = "path_budget"
_CONNECTOR = "connector"
_MAX_PATHS = 1000


@dataclass(frozen=True)
class ChangedLines:
    """The inclusive Git ranges for one side of a comparison."""

    path: str
    ranges: _Ranges


def code_projection(topology: Row) -> Row:
    """Keep the original coverage but store only the facts used by code queries."""
    parts = []
    for part in _records(topology.get("explorer")):
        items = []
        for symbol in _records(part.get("symbols")):
            items.append(
                {
                    key: symbol[key]
                    for key in (
                        "id",
                        "kind",
                        "qualified_name",
                        "module",
                        "module_file",
                        "lexical_parent_id",
                        "is_test",
                        "body_end_line",
                        "evidence_ids",
                    )
                    if key in symbol
                }
            )
        calls = []
        for call in _records(part.get("calls")):
            calls.append(
                {
                    key: call[key]
                    for key in (
                        "id",
                        "source_definition_id",
                        "source_module",
                        "source_file",
                        "target_definition_id",
                        "expression",
                        "targets",
                        "status",
                        "evidence_ids",
                    )
                    if key in call
                }
            )
        parts.append(
            {
                "part": part.get("part"),
                "language": part.get("language"),
                "symbols": items,
                "files": part.get("files"),
                "calls": calls,
            }
        )
    return topology | {"explorer": parts}


def connector_calls(topology: Row) -> Iterator[Row]:
    """Project the Core's joined facts without inferring any additional targets."""
    locations = _object(topology.get("locations", {}))
    for row in _records(topology.get("connectors")):
        scope = _text(row, "source_part")
        source = _endpoint("definition", row.get("source_definition_id"), scope)
        target = None
        sites = [(scope, field, row.get(field)) for field in ("call_evidence", "import_evidence")]
        if row.get("state") == _MEASURED:
            entry = _object(row["target"])
            part = _text(entry, "part")
            target = _endpoint("definition", entry.get("definition_id"), part)
            sites.append((part, "definition_evidence", entry.get("definition_evidence")))
            if row["kind"] == _HTTP:
                sites.append((part, "route_evidence", entry.get("route_evidence")))
                for cite in _strings(entry, "registration_evidence"):
                    sites.append((part, "registration_evidence", cite))
        evidence = []
        for part, role, receipt in sites:
            if isinstance(receipt, str) and receipt in locations:
                place = _object(locations[receipt])
                if isinstance(place.get("line"), int) and place["line"]:
                    evidence.append(dict(place, part=part, role=role, evidence_id=receipt))
        linked = source and target and len(evidence) == len(sites)
        yield {
            "id": json.dumps([_CONNECTOR, row["kind"], row["call_evidence"]]),
            "part": scope,
            _CONNECTOR: row,
            "source": source,
            "target": target if linked else None,
            "resolution": _RESOLVED if linked else "unresolved",
            "evidence": evidence,
        }


def _locations(body: Row, field: str) -> list[Row]:
    return [
        {
            key: item[key]
            for key in ("path", "line", "end_line", "reference", "part", "role")
            if key in item
        }
        for item in _records(body.get(field))
        if item.get("path") and item.get("reference") and item.get("line")
    ]


def _definition(db: sqlite3.Connection, key: str) -> Row | None:
    hit = db.execute("SELECT body FROM element WHERE id=?", (key,)).fetchone()
    if not hit:
        return None
    item = _object(json.loads(hit[0]))
    places = _locations(item, "declaration_evidence")
    if not places:
        return None
    return {
        "id": key,
        "name": item["name"],
        "part": item.get("part"),
        "is_test": item.get("is_test"),
        "location": places[0],
    }


def _changed_symbols(
    db: sqlite3.Connection, changes: Iterable[ChangedLines], gaps: set[str]
) -> Iterator[str]:
    ranges = {change.path: change.ranges for change in changes}
    if not ranges:
        return
    spans: dict[str, list[tuple[int, int]]] = {}
    for key, raw in db.execute(
        "SELECT id, body FROM element WHERE json_type(body,'$.declaration_evidence')='array' "
        "ORDER BY id"
    ):
        body = _object(json.loads(raw))
        for place in _locations(body, "declaration_evidence"):
            path = _text(place, "path")
            if path not in ranges:
                continue
            start = _number(place, "line", 1, 2**31 - 1)
            end = _number(place, "end_line", start, 2**31 - 1)
            end = (
                _number(body, "body_end_line", end, 2**31 - 1) if body.get("body_end_line") else end
            )
            if any(left <= end and right >= start for left, right in ranges[path]):
                spans.setdefault(path, []).append((start, end))
                yield key
                break
    for name, changes_in_file in ranges.items():
        covered = sorted(spans.get(name, []))
        for left, right in changes_in_file:
            for start, end in covered:
                if start > left or left > right:
                    break
                left = max(left, end + 1)
            if left <= right:
                gaps.add("changes_outside_recorded_definitions")
                return


def _test_candidates(db: sqlite3.Connection, starts: list[str], focused: bool) -> list[str]:
    # Only an exhausted forward search can exclude a seed. A partial set can
    # order the reverse search, but cannot prove that a test has no path.
    if not starts or (not focused and len(starts) <= _MAX_PATHS):
        return starts
    reachable = db.execute(
        "WITH RECURSIVE reach(id) AS ("
        " SELECT id FROM element WHERE json_extract(body,'$.is_test')=1"
        " UNION SELECT r.target FROM reach JOIN relation r ON r.source=reach.id"
        " WHERE r.kind='call' AND r.target IS NOT NULL"
        " AND json_extract(r.body,'$.resolution')='resolved' LIMIT ?"
        ") SELECT id FROM reach",
        (_MAX_EDGES + 1,),
    )
    candidates = {key for (key,) in reachable}
    if focused and len(candidates) <= _MAX_EDGES:
        return [key for key in starts if key in candidates]
    return sorted(starts, key=lambda key: key not in candidates)


def _steps(db: sqlite3.Connection, symbol: str, inbound: bool) -> Iterator[Row]:
    statement = (
        "SELECT body FROM relation WHERE target=? AND kind='call' ORDER BY id"
        if inbound
        else "SELECT body FROM relation WHERE source=? AND kind='call' ORDER BY id"
    )
    for (body,) in db.execute(statement, (symbol,)):
        yield _object(json.loads(body))


def inventory(db: sqlite3.Connection, gaps: set[str]) -> Row:
    """State the observed limits even for an empty search or traversal."""
    raw = db.execute("SELECT coverage FROM analysis").fetchone()[0]
    if not raw:
        raise ValueError("the snapshot has no observed source")
    coverage = _object(json.loads(raw))
    parts = list(_records(coverage.get("parts")))
    if coverage.get("complete") is not True or coverage.get("truncated") or not parts:
        gaps.add("incomplete_or_unknown_inventory")
    if any(_object(part["facts"]).get("calls") is None for part in parts):
        gaps.add("missing_call_inventory")
    if coverage.get("call_coverage_partial"):
        gaps.add("partial_or_unknown_call_coverage")
    unresolved = db.execute(
        "SELECT count(*) FROM relation WHERE kind='call' AND "
        "(target IS NULL OR json_extract(body,'$.resolution') IS NOT 'resolved')"
    ).fetchone()[0]
    if unresolved:
        gaps.add("unlinked_calls")
    tests = db.execute(
        "SELECT count(*) FROM element WHERE json_extract(body,'$.is_test')=1"
    ).fetchone()[0]
    if not tests:
        gaps.add("no_test_definitions_observed")
    return {
        "unlinked_calls": unresolved,
        "parts": len(parts),
        "test_definitions": tests,
        "test_coverage": "partial" if tests else "unknown",
    }


def paths(
    db: sqlite3.Connection,
    *,
    symbol: str | None = None,
    changes: Iterable[ChangedLines] = (),
    inbound: bool = True,
    depth: int = 12,
    tests_only: bool = False,
) -> Row:
    """Find one shortest measured path to each reachable symbol per starting definition."""
    if not 1 <= depth <= 32:
        raise ValueError("depth must be between 1 and 32")
    gaps: set[str] = set()
    coverage = inventory(db, gaps)
    starts = [symbol] if symbol else list(_changed_symbols(db, changes, gaps))
    if inbound:
        starts = _test_candidates(db, starts, tests_only)
    items: list[Row] = []
    remaining = _MAX_EDGES
    for start in starts:
        first = _definition(db, start)
        if first is None:
            gaps.add("missing_definition_evidence")
            continue
        if len(items) >= _MAX_PATHS:
            gaps.add(_PATH_BUDGET)
            break
        if not tests_only or first["is_test"]:
            items.append({"role": "seed", "symbol": first, "calls": []})
        pending: deque[tuple[str, list[Row]]] = deque([(start, [])])
        seen = {start}
        while pending:
            current, trail = pending.popleft()
            for edge in _steps(db, current, inbound):
                remaining -= 1
                if remaining < 0 or len(items) >= _MAX_PATHS:
                    gaps.add(_PATH_BUDGET)
                    break
                key = edge.get("source" if inbound else "target")
                if not isinstance(key, str) or edge.get("resolution") != _RESOLVED:
                    gaps.add("unlinked_calls")
                    continue
                if key in seen:
                    continue
                if len(trail) >= depth:
                    gaps.add("depth_limit")
                    break
                sites = _locations(edge, "evidence")
                node = _definition(db, key)
                if not sites or node is None or edge.get("origin_evidence_incomplete"):
                    gaps.add("missing_path_evidence")
                    continue
                step: Row = {
                    "relation": edge["id"],
                    "caller": edge["source"],
                    "caller_name": edge.get("source_name"),
                    "callee_name": edge.get("target_name"),
                    "callee": edge["target"],
                    "locations": sites,
                }
                if _CONNECTOR in edge:
                    step[_CONNECTOR] = edge[_CONNECTOR]
                chain = [step, *trail] if inbound else [*trail, step]
                seen.add(key)
                if not tests_only or node["is_test"]:
                    item: Row = {
                        "role": "caller" if inbound else "callee",
                        "seed": start,
                        "symbol": node,
                        "calls": chain,
                    }
                    if tests_only:
                        item["changed_definition"] = first
                    items.append(item)
                pending.append((key, chain))
            if _PATH_BUDGET in gaps:
                break
        if _PATH_BUDGET in gaps:
            break
    return {"items": items, "coverage": coverage, "gaps": sorted(gaps)}
