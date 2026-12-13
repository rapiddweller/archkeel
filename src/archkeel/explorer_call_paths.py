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

from .cli.impact_git import FileChange
from .explorer_records import _records, endpoint, record_object, strings
from .explorer_source import Row, _number, _text

_Ranges = tuple[tuple[int, int], ...]
_MAX_EDGES = 10000
_MEASURED = "measured"
_HTTP = "http"
RESOLVED = "resolved"
_PARTIAL = "partially_resolved"
_TYPESCRIPT = "typescript"
CANDIDATE = "source_candidate"
_LINKED = "linked"
_CONSTRUCTED = "constructed"
_PATH_BUDGET = "path_budget"
_CONNECTOR = "connector"
_MAX_PATHS = 1000


@dataclass(frozen=True)
class ChangedLines:
    """The inclusive Git ranges for one side of a comparison."""

    path: str
    ranges: _Ranges


def _navigation(part: Row, locations: Row) -> dict[str, Row]:
    """Keep the linked producer's written paths distinct from resolved calls."""
    candidates: dict[str, Row] = {}
    ambiguous: set[str] = set()
    for row in _records(part.get("source_call_candidates")):
        key = _text(row, "call_id")
        if key in candidates or row.get("trust") != _LINKED:
            ambiguous.add(key)
        candidates[key] = row
    if not candidates:
        return {}
    imports = {_text(r, "id"): strings(r, "evidence_ids") for r in _records(part.get("imports"))}
    links = {}
    for key, row in candidates.items():
        if key in ambiguous:
            continue
        binding = record_object(row["binding"])
        chain = [row]
        if binding.get("kind") == _CONSTRUCTED:
            constructor = _text(binding, "constructor_id")
            if constructor in ambiguous or constructor not in candidates:
                continue
            origin = candidates[constructor]
            if origin["declaration_id"] != binding["class_id"]:
                continue
            chain.append(origin)
        ids: list[str] = []
        missing = False
        for candidate in chain:
            ids.extend(
                (_text(candidate, "call_evidence"), _text(candidate, "declaration_evidence"))
            )
            witness = record_object(candidate["binding"])
            for field in ("import_id", "export_id"):
                if field in witness:
                    receipts = imports.get(_text(witness, field))
                    if not receipts:
                        missing = True
                        break
                    ids.extend(receipts)
        if not missing and all(
            i in locations and record_object(locations[i]).get("line") for i in ids
        ):
            links[key] = {
                "target_definition_id": row["declaration_id"],
                "status": CANDIDATE,
                "binding": binding,
                "evidence_ids": list(dict.fromkeys(ids)),
            }
    return links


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
        links = _navigation(part, record_object(topology.get("locations", {})))
        typescript = part.get("language") == _TYPESCRIPT
        calls = []
        for call in _records(part.get("calls")):
            projected: Row = {
                key: call[key]
                for key in (
                    "id",
                    "source_definition_id",
                    "source_module",
                    "source_file",
                    "target_definition_id",
                    "expression",
                    "reason",
                    "targets",
                    "status",
                    "evidence_ids",
                )
                if key in call
            }
            if typescript and call.get("target_definition_id") and call["status"] == _PARTIAL:
                projected.update(status=CANDIDATE, binding={"kind": "compiler_signature"})
            link = links.get(_text(call, "id"))
            if link and not call.get("target_definition_id") and call.get("source_definition_id"):
                if strings(link, "evidence_ids")[0] in strings(call, "evidence_ids"):
                    projected.update(link)
            calls.append(projected)
        parts.append(
            {
                **{k: part.get(k) for k in ("part", "language", "files", "imports")},
                "symbols": items if part.get("symbols") is not None else None,
                "calls": calls if part.get("calls") is not None else None,
            }
        )
    return topology | {"explorer": parts}


def connector_calls(topology: Row) -> Iterator[Row]:
    """Project the Core's joined facts without inferring any additional targets."""
    locations = record_object(topology.get("locations", {}))
    for row in _records(topology.get("connectors")):
        scope = _text(row, "source_part")
        source = endpoint("definition", row.get("source_definition_id"), scope)
        target = None
        sites = [(scope, field, row.get(field)) for field in ("call_evidence", "import_evidence")]
        if row.get("state") == _MEASURED:
            entry = record_object(row["target"])
            part = _text(entry, "part")
            target = endpoint("definition", entry.get("definition_id"), part)
            sites.append((part, "definition_evidence", entry.get("definition_evidence")))
            if row["kind"] == _HTTP:
                sites.append((part, "route_evidence", entry.get("route_evidence")))
                for cite in strings(entry, "registration_evidence"):
                    sites.append((part, "registration_evidence", cite))
        evidence = []
        for part, role, receipt in sites:
            if isinstance(receipt, str) and receipt in locations:
                place = record_object(locations[receipt])
                if isinstance(place.get("line"), int) and place["line"]:
                    evidence.append(dict(place, part=part, role=role, evidence_id=receipt))
        linked = source and target and len(evidence) == len(sites)
        yield {
            "id": json.dumps([_CONNECTOR, row["kind"], row["call_evidence"]]),
            "part": scope,
            _CONNECTOR: row,
            "source": source,
            "target": target if linked else None,
            "resolution": RESOLVED if linked else "unresolved",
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
    if not (hit := db.execute("SELECT body FROM element WHERE id=?", (key,)).fetchone()):
        return None
    item = record_object(json.loads(hit[0]))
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


@dataclass(frozen=True)
class _Declaration:
    key: str
    path: str
    name: str
    part: str
    start: int
    end: int


def _declarations(db: sqlite3.Connection, files: set[str]) -> Iterator[_Declaration]:
    if not files:
        return
    for key, raw in db.execute(
        "SELECT id, body FROM element WHERE json_type(body,'$.declaration_evidence')='array' "
        "ORDER BY id"
    ):
        body = record_object(json.loads(raw))
        for place in _locations(body, "declaration_evidence"):
            path = _text(place, "path")
            if path not in files:
                continue
            start = _number(place, "line", 1, 2**31 - 1)
            end = _number(place, "end_line", start, 2**31 - 1)
            if body.get("body_end_line"):
                end = _number(body, "body_end_line", end, 2**31 - 1)
            part = _text(body, "part") if body.get("part") is not None else ""
            yield _Declaration(key, path, _text(body, "name"), part, start, end)


def _by_name(
    db: sqlite3.Connection, files: set[str]
) -> dict[str, dict[tuple[str, str], list[_Declaration]]]:
    index: dict[str, dict[tuple[str, str], list[_Declaration]]] = {}
    for item in _declarations(db, files):
        index.setdefault(item.path, {}).setdefault((item.name, item.part), []).append(item)
    return index


def continued_definitions(
    before: sqlite3.Connection, after: sqlite3.Connection, changes: Iterable[FileChange]
) -> tuple[set[str], set[str]]:
    """Pair a body cut with its unique declaration at the corresponding empty hunk."""
    pairs = [
        change
        for change in changes
        if change.before_path and change.after_path and (change.before_empty or change.after_empty)
    ]
    old = _by_name(before, {change.before_path for change in pairs if change.before_path})
    new = _by_name(after, {change.after_path for change in pairs if change.after_path})
    before_ids: set[str] = set()
    after_ids: set[str] = set()
    for change in pairs:
        left = old.get(change.before_path or "", {})
        right = new.get(change.after_path or "", {})
        for name in left.keys() & right.keys():
            if len(left[name]) != 1 or len(right[name]) != 1:
                continue
            (previous,), (current,) = left[name], right[name]
            if any(
                previous.start <= gap.after_line <= previous.end
                and current.start < gap.opposite_start <= current.end
                for gap in change.before_empty
            ):
                before_ids.add(previous.key)
            if any(
                current.start <= gap.after_line <= current.end
                and previous.start < gap.opposite_start <= previous.end
                for gap in change.after_empty
            ):
                after_ids.add(current.key)
    return before_ids, after_ids


def _changed_symbols(
    db: sqlite3.Connection, changes: Iterable[ChangedLines], gaps: set[str]
) -> Iterator[str]:
    ranges = {change.path: change.ranges for change in changes}
    spans: dict[str, list[tuple[int, int]]] = {}
    seen: set[str] = set()
    for item in _declarations(db, set(ranges)):
        if any(left <= item.end and right >= item.start for left, right in ranges[item.path]):
            spans.setdefault(item.path, []).append((item.start, item.end))
            if item.key not in seen:
                seen.add(item.key)
                yield item.key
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
    candidates = {
        key
        for (key,) in db.execute(
            "SELECT id FROM element WHERE json_extract(body,'$.is_test')=1 LIMIT ?",
            (_MAX_EDGES + 1,),
        )
    }
    remaining = _MAX_EDGES
    pending = deque(sorted(candidates))
    while pending and remaining and len(candidates) <= _MAX_EDGES:
        for target, resolution in db.execute(
            "SELECT target,json_extract(body,'$.resolution') FROM relation "
            "WHERE source=? AND kind='call' LIMIT ?",
            (pending.popleft(), remaining),
        ):
            remaining -= 1
            if target and target not in candidates and resolution in (RESOLVED, CANDIDATE):
                candidates.add(target)
                pending.append(target)
    if focused and remaining and not pending:
        return [key for key in starts if key in candidates]
    return sorted(starts, key=lambda key: key not in candidates)


def _steps(db: sqlite3.Connection, symbol: str, inbound: bool) -> Iterator[Row]:
    statement = (
        "SELECT body FROM relation WHERE target=? AND kind='call' ORDER BY id"
        if inbound
        else "SELECT body FROM relation WHERE source=? AND kind='call' ORDER BY id"
    )
    for (body,) in db.execute(statement, (symbol,)):
        yield record_object(json.loads(body))


def store_inventory(db: sqlite3.Connection) -> None:
    """Count the published relations once, after all connectors have been inserted."""
    db.execute(
        "UPDATE analysis SET coverage=json_set(coverage,'$.inventory',json_object("
        "'test_definitions',(SELECT count(*) FROM element WHERE json_extract(body,'$.is_test')=1),"
        "'unlinked_calls',gaps,'source_candidates',candidates)) FROM ("
        "SELECT count(*) FILTER (WHERE target ISNULL OR state ISNULL OR state NOT IN (?,?)) gaps,"
        "count(*) FILTER (WHERE target IS NOT NULL AND state=?) candidates FROM "
        "(SELECT target,json_extract(body,'$.resolution') state FROM relation WHERE kind='call'))",
        (RESOLVED, CANDIDATE, CANDIDATE),
    )


def inventory(db: sqlite3.Connection, gaps: set[str]) -> Row:
    """State the observed limits even for an empty search or traversal."""
    if not (raw := db.execute("SELECT coverage FROM analysis").fetchone()[0]):
        raise ValueError("the snapshot has no observed source")
    coverage = record_object(json.loads(raw))
    parts = list(_records(coverage.get("parts")))
    if coverage.get("complete") is not True or coverage.get("truncated") or not parts:
        gaps.add("incomplete_or_unknown_inventory")
    if any(record_object(part["facts"]).get("calls") is None for part in parts):
        gaps.add("missing_call_inventory")
    if coverage.get("call_coverage_partial"):
        gaps.add("partial_or_unknown_call_coverage")
    counts = record_object(coverage["inventory"])
    if counts["unlinked_calls"]:
        gaps.add("unlinked_calls")
    tests = counts["test_definitions"]
    if not tests:
        gaps.add("no_test_definitions_observed")
    return {
        **{k: coverage[k] for k in ("collection_gaps", "collection_gaps_total") if k in coverage},
        **counts,
        "parts": len(parts),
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
    continued: Iterable[str] = (),
    bindings: dict[str, set[str]] | None = None,
) -> Row:
    """Find one shortest static path to each reachable symbol per starting definition."""
    if not 1 <= depth <= 32:
        raise ValueError("depth must be between 1 and 32")
    gaps: set[str] = set()
    coverage = inventory(db, gaps)
    definitions = {symbol} if symbol else set(_changed_symbols(db, changes, gaps)) | set(continued)
    starts = sorted(definitions | set(bindings or ()))
    if inbound:
        starts = _test_candidates(db, starts, tests_only)
    items: list[Row] = []
    remaining = _MAX_EDGES
    for start in starts:
        # A deployment-only change affects this edge, not every user of its handler.
        via = bindings[start] if bindings and start not in definitions else None
        first = _definition(db, start)
        if first is None:
            gaps.add("missing_definition_evidence")
            continue
        if len(items) >= _MAX_PATHS:
            gaps.add(_PATH_BUDGET)
            break
        if not tests_only or first["is_test"]:
            items.append({"role": "seed", "symbol": first, "calls": []})
        frontier: dict[str, tuple[Row, list[Row], bool]] = {start: (first, [], False)}
        seen = {start}
        while frontier:
            # Finish the level before publishing. A resolved tie wins in either SQL order.
            following: dict[str, tuple[Row, list[Row], bool]] = {}
            for current, (_, trail, partial) in frontier.items():
                for edge in _steps(db, current, inbound):
                    remaining -= 1
                    if remaining < 0 or len(items) >= _MAX_PATHS:
                        gaps.add(_PATH_BUDGET)
                        break
                    if via and not trail and edge["id"] not in via:
                        continue
                    key = edge.get("source" if inbound else "target")
                    if not isinstance(key, str) or edge.get("resolution") not in (
                        RESOLVED,
                        CANDIDATE,
                    ):
                        gaps.add("unlinked_calls")
                        continue
                    if key in seen:
                        continue
                    if len(trail) >= depth:
                        gaps.add("depth_limit")
                        break
                    candidate = partial or edge["resolution"] == CANDIDATE
                    if key in following and (candidate or not following[key][2]):
                        continue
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
                    if edge["resolution"] == CANDIDATE:
                        step["resolution"] = CANDIDATE
                        step["binding"] = edge["binding"]
                    if _CONNECTOR in edge:
                        step[_CONNECTOR] = edge[_CONNECTOR]
                    chain = [step, *trail] if inbound else [*trail, step]
                    following[key] = (node, chain, candidate)
                if _PATH_BUDGET in gaps:
                    break
            for key, (node, chain, partial) in following.items():
                if len(items) >= _MAX_PATHS:
                    gaps.add(_PATH_BUDGET)
                    break
                seen.add(key)
                if not tests_only or node["is_test"]:
                    item: Row = {
                        "role": "caller" if inbound else "callee",
                        "seed": start,
                        "symbol": node,
                        "calls": chain,
                    }
                    if via:
                        item["changed_binding"] = chain[-1]["relation"]
                    elif tests_only:
                        item["changed_definition"] = first
                    if partial:
                        gaps.add("source_only_paths")
                    items.append(item)
            frontier = following
            if _PATH_BUDGET in gaps:
                break
        if _PATH_BUDGET in gaps:
            break
    return {"items": items, "coverage": coverage, "gaps": sorted(gaps)}
