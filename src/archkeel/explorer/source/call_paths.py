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

from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.rows import record_object
from . import call_evidence
from .impact_git import FileChange

_Ranges = tuple[tuple[int, int], ...]
_MAX_EDGES = 10000
RESOLVED = "resolved"
CANDIDATE = "source_candidate"
_PATH_BUDGET = "path_budget"
_CONNECTOR = "connector"
_MAX_PATHS = 1000
_NAVIGATION_HINT = "Call request_navigation() to resolve more calls of this project."


@dataclass(frozen=True)
class ChangedLines:
    """The inclusive Git ranges for one side of a comparison."""

    path: str
    ranges: _Ranges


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
    for (
        key,
        name,
        part,
        body_end_line,
        loc_path,
        loc_line,
        loc_end_line,
        loc_ref,
        raw,
    ) in db.execute(
        f"WITH {call_evidence.ALL_ELEMENTS_CTE} "
        "SELECT id, name, part, body_end_line, loc_path, loc_line, loc_end_line, loc_ref, body "
        f"FROM all_el WHERE {call_evidence.LOCATED_DEFINITION} ORDER BY id"
    ):
        body = record_object(json.loads(raw)) if raw else {}
        for place in call_evidence.declaration_locations(
            loc_path, loc_line, loc_end_line, loc_ref, part, body
        ):
            path = text_arg(place, "path")
            if path not in files:
                continue
            start = number_arg(place, "line", 1, 2**31 - 1)
            end = number_arg(place, "end_line", start, 2**31 - 1)
            if body_end_line:
                end = number_arg({"body_end_line": body_end_line}, "body_end_line", end, 2**31 - 1)
            yield _Declaration(
                str(key),
                path,
                str(name),
                str(part) if part is not None else "",
                start,
                end,
            )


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
    # A partial forward search may order the reverse search but cannot exclude a seed.
    if not starts or (not focused and len(starts) <= _MAX_PATHS):
        return starts
    candidates = {
        str(key)
        for (key,) in db.execute(
            f"WITH {call_evidence.ALL_ELEMENTS_CTE} SELECT id FROM all_el "
            f"WHERE is_test=1 AND {call_evidence.DEFINITION_FILTER} LIMIT ?",
            (_MAX_EDGES + 1,),
        )
    }
    remaining = _MAX_EDGES
    pending = deque(sorted(candidates))
    while pending and remaining and len(candidates) <= _MAX_EDGES:
        for target, resolution in db.execute(
            f"WITH {call_evidence.ALL_RELATIONS_CTE} "
            "SELECT target, resolution FROM all_rel "
            "WHERE source_key=? AND source IS NOT NULL AND kind='call' LIMIT ?",
            (pending.popleft(), remaining),
        ):
            remaining -= 1
            if target and target not in candidates and resolution in (RESOLVED, CANDIDATE):
                candidates.add(str(target))
                pending.append(str(target))
    if focused and remaining and not pending:
        return [key for key in starts if key in candidates]
    return sorted(starts, key=lambda key: key not in candidates)


def _steps(db: sqlite3.Connection, symbol: str, inbound: bool) -> Iterator[Row]:
    # Keep the outbound comparison on the indexed key, before caller normalization.
    column = "target" if inbound else "source_key"
    statement = (
        f"WITH {call_evidence.ALL_RELATIONS_CTE} "
        "SELECT id, source, target, kind, part, resolution, fact_id, "
        "source_name, target_name, body "
        f"FROM all_rel WHERE {column}=? AND kind='call' ORDER BY id"
    )
    rows = db.execute(statement, (symbol,)).fetchall()
    ev_by_rel = call_evidence.code_relation_evidence(db, [str(r[0]) for r in rows])
    for (
        rel_id,
        source,
        target,
        kind,
        part,
        resolution,
        fact_id,
        source_name,
        target_name,
        raw,
    ) in rows:
        body = record_object(json.loads(raw)) if raw else {}
        body.update(
            id=str(rel_id),
            source=source,
            kind=str(kind),
            source_name=source_name,
            target_name=target_name,
        )
        if target is not None:
            body["target"] = str(target)
        if part is not None:
            body["part"] = str(part)
        if resolution is not None:
            body["resolution"] = str(resolution)
        if fact_id is not None:
            body["fact_id"] = str(fact_id)
        if ev := ev_by_rel.get(str(rel_id)):
            body["evidence"] = ev
        yield body


def _call_limitations(raw: str | None) -> Row:
    items = json.loads(raw) if raw is not None else []
    if not isinstance(items, list):
        raise ValueError("invalid call coverage limitations")
    shown: list[Row] = []
    remaining = 2048
    for item in items:
        entry = record_object(item)
        if (
            "part" not in entry
            or not isinstance(entry["part"], str | None)
            or not isinstance(entry.get("reason"), str)
        ):
            raise ValueError("invalid call coverage limitation")
        remaining -= len(json.dumps(entry)) + 2
        if remaining < 0:
            break
        shown.append(entry)
    return {
        "call_coverage_limitations": shown,
        "call_coverage_limitations_total": len(items),
        "call_coverage_limitations_truncated": len(shown) < len(items),
    }


def inventory(db: sqlite3.Connection, gaps: set[str]) -> Row:
    """State the observed limits directly from `code.code_coverage` and `main.coverage_part`."""
    cov_row = db.execute(
        "SELECT test_definitions, unlinked_calls, source_candidates, "
        "statically_resolved_calls, call_coverage_partial, call_coverage_limitations_json "
        "FROM code.code_coverage LIMIT 1"
    ).fetchone()
    if cov_row is None:
        raise ValueError("the snapshot has no observed source")
    tests, unlinked, candidates, static_calls, call_partial, limitations = cov_row
    # Base can omit calls that the Code scan requested. Only Code knows their coverage.
    part_count, missing_calls, not_navigated = db.execute(
        "WITH inventory AS (SELECT coalesce(part,'') AS scope, count(*) AS files, "
        "count(calls) AS measured FROM code.code_file WHERE status != 'excluded' "
        "GROUP BY coalesce(part,'')) "
        "SELECT count(*), count(*) FILTER (WHERE i.files IS NULL OR i.measured < i.files), "
        "EXISTS (SELECT 1 FROM code.code_file WHERE source_calls_state='not_requested') "
        "FROM main.coverage_part p LEFT JOIN inventory i ON i.scope=p.part"
    ).fetchone()
    shown_gaps: list[Row] = []
    gap_count = 0
    remaining_bytes = 2048
    for gid, gpart, gkind, greason, gev_json in db.execute(
        "SELECT json_extract(body,'$.id') AS id, part, kind, reason, "
        "json_group_array(evidence_id) FILTER (WHERE evidence_id IS NOT NULL) "
        "FROM code.code_file_gap "
        "GROUP BY part, id, CASE WHEN id IS NULL THEN seq END ORDER BY min(seq)"
    ):
        gap_count += 1
        if remaining_bytes <= 0:
            continue
        item: Row = {
            "id": gid,
            "part": gpart,
            "kind": gkind,
            "reason": greason,
            "evidence": json.loads(gev_json or "[]"),
        }
        size = len(json.dumps(item)) + 2
        if size <= remaining_bytes:
            shown_gaps.append(item)
            remaining_bytes -= size
    if not part_count or missing_calls or call_partial:
        gaps.add("incomplete_or_unknown_inventory")
    if missing_calls:
        gaps.add("missing_call_inventory")
    if call_partial:
        gaps.add("partial_or_unknown_call_coverage")
    if not_navigated:
        gaps.add("navigation_not_requested")
    if unlinked:
        gaps.add("unlinked_calls")
    if not tests:
        gaps.add("no_test_definitions_observed")
    return {
        **_call_limitations(limitations),
        **({"next_action": _NAVIGATION_HINT} if not_navigated else {}),
        **(
            {"collection_gaps": shown_gaps, "collection_gaps_total": gap_count} if gap_count else {}
        ),
        "test_definitions": int(tests or 0),
        "unlinked_calls": int(unlinked or 0),
        "source_candidates": int(candidates or 0),
        "statically_resolved_calls": static_calls,
        "parts": part_count,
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
    summary: tuple[Row, frozenset[str]] | None = None,
) -> Row:
    """Keep each direct site of a symbol and one shortest path for each further definition."""
    if not 1 <= depth <= 32:
        raise ValueError("depth must be between 1 and 32")
    gaps: set[str] = set()
    if summary is None:
        coverage = inventory(db, gaps)
    else:
        coverage, observed = summary
        gaps.update(observed)
    definitions = {symbol} if symbol else set(_changed_symbols(db, changes, gaps)) | set(continued)
    starts = sorted(definitions | set(bindings or ()))
    if inbound:
        starts = _test_candidates(db, starts, tests_only)
    items: list[Row] = []
    remaining = _MAX_EDGES
    for start in starts:
        # A deployment-only change affects this edge, not every user of its handler.
        via = bindings[start] if bindings and start not in definitions else None
        first = call_evidence.definition(db, start)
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
            direct = symbol is not None and start in frontier
            direct_sites: list[tuple[Row, list[Row], bool]] = []
            for current, (_, trail, partial) in frontier.items():
                for edge in _steps(db, current, inbound):
                    remaining -= 1
                    if remaining < 0 or len(items) + len(direct_sites) >= _MAX_PATHS:
                        gaps.add(_PATH_BUDGET)
                        break
                    if via and not trail and edge["id"] not in via:
                        continue
                    if edge["source"] is None:
                        gaps.add("missing_caller")
                        continue
                    key = edge.get("source" if inbound else "target")
                    if not isinstance(key, str) or edge.get("resolution") not in (
                        RESOLVED,
                        CANDIDATE,
                    ):
                        gaps.add("unlinked_calls")
                        continue
                    if key in seen and not direct:
                        continue
                    if len(trail) >= depth:
                        gaps.add("depth_limit")
                        break
                    candidate = partial or edge["resolution"] == CANDIDATE
                    preferred = key not in following or (not candidate and following[key][2])
                    if not preferred and not direct:
                        continue
                    sites = call_evidence.locations(edge, "evidence")
                    node = (
                        following[key][0] if key in following else call_evidence.definition(db, key)
                    )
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
                        "resolution": edge["resolution"],
                    }
                    if edge["resolution"] == CANDIDATE:
                        step["binding"] = edge["binding"]
                        if edge.get("reason"):
                            step["reason"] = edge["reason"]
                    if _CONNECTOR in edge:
                        step[_CONNECTOR] = edge[_CONNECTOR]
                    chain = [step, *trail] if inbound else [*trail, step]
                    result = (node, chain, candidate)
                    if direct:
                        direct_sites.append(result)
                    if preferred and key not in seen:
                        following[key] = result
                if _PATH_BUDGET in gaps:
                    break
            seen.update(following)
            for node, chain, partial in direct_sites if direct else following.values():
                if len(items) >= _MAX_PATHS:
                    gaps.add(_PATH_BUDGET)
                    break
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
