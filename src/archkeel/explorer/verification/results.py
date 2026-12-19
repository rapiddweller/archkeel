# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The published verification result and window/finding queries on the format-26 Base store."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path
from typing import Any, cast

from ..records.filters import (
    FindingFilter,
    FindingGroup,
    number_arg,
    require_component,
    require_window_cursor,
    text_arg,
)
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, bounded, cursor_scope, fit_page, parse_cursor
from ..records.rows import record_object, row_iter
from ..snapshot.store import SnapshotIdentity
from .finding import located_finding, with_source_references
from .projection import (
    VerificationProjection,
    result_rows,
    result_slots,
    target_row,
)
from .verdict import (
    NO_VERDICT,
    Freshness,
    finding_where,
    snapshot_freshness,
    stored_verdict,
    untrusted_text,
)
from .window_guidance import PAGE_GUIDANCE, class_page, guided, window_location_ids

_BIG_ROW = ANSWER_BYTES // 4


def read_verification(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
    *,
    projection: VerificationProjection,
) -> Row:
    """Page the stored verification and link matching diagnostics. Eval owns verdicts and totals."""
    published, stated, holds = projection
    freshness = snapshot_freshness(db, root, current, digests)
    if published is None:
        return {"snapshot": snapshot, "kind": "discovery", "verification": None} | freshness
    row_text, _, part_text = (text_arg(args, "cursor", "0") or "0").partition(":")
    start, offset = int(row_text), int(part_text or 0)
    limit = number_arg(args, "limit", 25, 200)
    if args.get("gap_order") == "located_first" and isinstance(gaps := published.get("gaps"), list):
        published = published | {
            "gaps": sorted(gaps, key=lambda gap: not record_object(gap).get("locations"))
        }
    slots: list[tuple[str, str | None] | None] = list(result_slots(published))
    if holds:
        slots.append(None)
    revision = published.get("revision")
    named = revision.get("contract_revision") if isinstance(revision, dict) else None
    identity_known = isinstance(named, str) and bool(named.strip())
    fresh = freshness["freshness"] == Freshness.FRESH
    kind = "current" if fresh and identity_known else "historical"

    elements: dict[tuple[str, str], str | None] = {}
    stop = start + (1 if offset else limit)

    def rows_of(slot: tuple[str, str | None] | None) -> list[Any]:
        if slot is None:
            assert holds is not None
            return [target_row(db, hold) for hold in holds.items[start:stop]]
        found = result_rows(published, slot)[start:stop]
        if slot in {("gaps", None), ("access_causes", None)}:
            return [
                with_source_references(db, row) if isinstance(row, dict) else row for row in found
            ]
        if slot == ("findings", None):
            return [located_finding(db, row, elements) for row in found]
        return found

    prepared = {slot: rows_of(slot) for slot in slots}
    big: dict[tuple[str, str | None] | None, str] = {}

    def answer(rows: int, size: int = 0) -> Row:
        """`rows` rows from `start`; with `size`, each big row at `start` is cut into parts."""
        page = dict(published)
        topology = {}
        names: set[str] = set()
        for slot, available in prepared.items():
            found = available[:rows]
            if size and slot in big:
                text = big[slot][offset : offset + size]
                found = [{"row_part": {"offset": offset, "text": text}}]
            elif offset:
                found = []
            if slot is None:
                assert holds is not None
                topology["target_holds"] = {
                    "total": holds.total,
                    "truncated": holds.truncated,
                    "items": found,
                }
                continue
            name, member = slot
            if member is None:
                page[name] = found
                names.update(
                    row["rule"]
                    for row in found
                    if isinstance(row, dict) and isinstance(row.get("rule"), str)
                )
            else:
                page[name] = record_object(page[name]) | {member: found}
        rest = size and any(len(text) > offset + size for text in big.values())
        taken = start + (1 if size else rows)
        more = (holds is not None and len(holds.items) > taken) or any(
            len(result_rows(published, slot)) > taken for slot in slots if slot is not None
        )
        return {
            "snapshot": snapshot,
            "kind": kind,
            "rationales": {
                rule: stated[rule]
                for rule in sorted(names)
                if isinstance(stated, dict) and rule in stated
            },
            "verification": page | {"kind": kind},
            **topology,
            "identity_known": identity_known,
            "next_cursor": f"{start}:{offset + size}" if rest else str(taken) if more else None,
        } | freshness

    def fits(value: Row) -> bool:
        return len(json.dumps(value).encode()) <= ANSWER_BYTES

    if not offset:
        rows = limit
        candidate = answer(rows)
        while not fits(candidate) and rows > 1:
            rows //= 2
            candidate = answer(rows)
        if fits(candidate):
            return candidate
    for slot, available in prepared.items():
        if available and len(text := json.dumps(available[0])) > _BIG_ROW:
            big[slot] = text
    size = max(map(len, big.values()), default=1)
    candidate = answer(1, size)
    while not fits(candidate) and size > 1:
        size //= 2
        candidate = answer(1, size)
    return bounded(candidate)


def _compact_scoped_coverage(db: sqlite3.Connection) -> list[Row]:
    """Summarize scoped coverage directly from `coverage_part`."""
    entries: list[Row] = []
    for (
        part,
        source_digest,
        state_source,
        state_windows,
        state_source_calls,
        selected_json,
        inputs_count,
        gap_ids_json,
    ) in db.execute(
        "SELECT part, source_digest, state_source, state_windows, state_source_calls, "
        "selected_files_json, inputs_count, gap_ids_json FROM coverage_part ORDER BY part"
    ):
        gap_ids = [g for g in json.loads(gap_ids_json or "[]") if isinstance(g, str)]
        selected = json.loads(selected_json or "[]")
        summary: Row = {
            "part": part or None,
            "source_digest": source_digest,
            "states": {
                "source": state_source,
                "windows": state_windows,
                "source_calls": state_source_calls,
            },
            "selected_files_count": len(selected) if isinstance(selected, list) else 0,
            "inputs_count": int(inputs_count or 0),
            "gap_ids": gap_ids[:25],
            "gap_count": len(gap_ids),
        }
        entries.append(summary)
    return entries


def _bound_aux(value: object, page_ids: set[str], budget: int) -> object:
    """Keep auxiliary window metadata compact when a store holds thousands of entries."""
    if value is None or len(json.dumps(value).encode()) <= budget:
        return value
    if isinstance(value, dict):
        compact: Row = {"truncated": True}
        for key, item in value.items():
            if isinstance(item, list):
                filtered = [
                    row for row in item if isinstance(row, dict) and row.get("id") in page_ids
                ]
                compact[key] = filtered
                compact[f"{key}_total"] = len(item)
            elif len(json.dumps(item).encode()) <= budget // 4:
                compact[key] = item
        return compact
    return {"truncated": True}


def _load_locations_by_ref(db: sqlite3.Connection, ref_ids: set[str]) -> dict[str, Row]:
    """Fetch only the `location` rows referenced by a window page."""
    if not ref_ids:
        return {}
    found: dict[str, Row] = {}
    ordered = sorted(ref_ids)
    for start in range(0, len(ordered), 900):
        chunk = ordered[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for ref_id, path, line, end_line, col in db.execute(
            "SELECT l.ref_id, sf.path, l.line, l.end_line, l.col "
            f"FROM location l JOIN source_file sf ON sf.file_id=l.file_id "
            f"WHERE l.ref_id IN ({marks})",
            chunk,
        ):
            loc: Row = {"path": str(path), "line": int(line)}
            if end_line is not None:
                loc["end_line"] = int(end_line)
            if col is not None:
                loc["column"] = int(col)
            found[str(ref_id)] = loc
    return found


def _collect_ref_ids(value: object, found: set[str]) -> None:
    if isinstance(value, dict):
        for key, item in value.items():
            if key in {"evidence", "evidence_ids", "locations"}:
                if isinstance(item, str) and item:
                    found.add(item)
                elif isinstance(item, list):
                    for entry in item:
                        if isinstance(entry, str) and entry:
                            found.add(entry)
            elif isinstance(item, (dict, list)):
                _collect_ref_ids(item, found)
    elif isinstance(value, list):
        for item in value:
            _collect_ref_ids(item, found)


def _read_rule_windows(db: sqlite3.Connection) -> dict[str, Row]:
    found: dict[str, Row] = {}
    for rule, ids_json, body_json in db.execute(
        "SELECT rule, ids_json, body_json FROM rule_window ORDER BY rule"
    ):
        body = json.loads(body_json) if body_json else {}
        if not isinstance(body, dict):
            body = {}
        body.setdefault("ids", json.loads(ids_json or "[]"))
        found[str(rule)] = body
    return found


def read_windows(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    result: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """Serve one byte-bounded page of published windows with only page-referenced locations."""
    component = text_arg(args, "component", "")
    cursor = text_arg(args, "cursor", "")
    limit = number_arg(args, "limit", 50, 200)
    require_component(db, component)
    draft = args.get("draft_own_state") is True
    if draft:
        require_window_cursor(cursor)
    freshness = snapshot_freshness(db, root, current, digests)
    if draft:
        inventories = {
            str(rule): json.loads(body_json)
            for rule, body_json in db.execute(
                "SELECT rule, body_json FROM window_inventory ORDER BY rule"
            )
        }
        windows_by_rule: dict[str, list[Row]] = {}
        for rule, body_json in db.execute(
            "SELECT rule, body_json FROM verification_window ORDER BY rule, id"
        ):
            windows_by_rule.setdefault(str(rule), []).append(json.loads(body_json))
        document: Row = {"window_inventory": inventories, "windows": windows_by_rule}
        render, remaining = class_page(document, component, cursor, result | freshness)
        return bounded(fit_page(render, min(limit, remaining)))

    where = "WHERE component_kind='assigned' AND component_id=?" if component else ""
    params = (component,) if component else ()
    matches: list[tuple[str, Row]] = []
    for rule, win_id, body_json in db.execute(
        f"SELECT rule, id, body_json FROM verification_window {where}", params
    ):
        key = json.dumps([str(rule), str(win_id)], separators=(",", ":"))
        matches.append((key, {"rule": str(rule), "window": json.loads(body_json)}))
    total = len(matches)
    scope = cursor_scope(snap, component)
    offset = parse_cursor(cursor, scope, total, "windows")
    candidates = sorted(matches, key=lambda item: item[0])[offset : offset + limit]
    rules_map = {
        str(rule): [str(kind), str(status)]
        for rule, kind, status in db.execute("SELECT id, kind, status FROM rule_verdict")
    }
    prepared = guided(
        [item for _, item in candidates],
        {"rules": rules_map, "rule_windows": _read_rule_windows(db)},
    )
    all_gaps = [
        json.loads(body_json)
        for (body_json,) in db.execute("SELECT body_json FROM collection_gap ORDER BY seq")
    ]
    premises_by_rule: dict[str, list[Row]] = {}
    for rule, body_json in db.execute(
        "SELECT rule, body_json FROM rule_premise ORDER BY rule, seq"
    ):
        premises_by_rule.setdefault(str(rule), []).append(json.loads(body_json))
    rust_indirect = [
        json.loads(body_json)
        for (body_json,) in db.execute("SELECT body_json FROM rust_indirect_call ORDER BY seq")
    ]
    scoped_coverage = _compact_scoped_coverage(db)

    def build_page(shown: int) -> Row:
        page_items = prepared[:shown]
        page_ids = {
            win_id
            for item in page_items
            if isinstance(win := item.get("window"), dict)
            and isinstance(win_id := win.get("id"), str)
        }
        ref_ids: set[str] = set()
        for item in page_items:
            _collect_ref_ids(item, ref_ids)
        page_locations = _load_locations_by_ref(db, ref_ids)
        page_gaps = [gap for gap in all_gaps if isinstance(gap, dict) and gap.get("id") in page_ids]
        cut = offset + shown < total
        return (
            result
            | {
                "items": page_items,
                "options": PAGE_GUIDANCE,
                "locations": page_locations,
                "scoped_coverage": scoped_coverage,
                "collection_gaps": page_gaps,
                "collection_gaps_total": len(all_gaps),
                "premises": _bound_aux(premises_by_rule or None, page_ids, ANSWER_BYTES // 4),
                "rust_indirect_calls": _bound_aux(
                    rust_indirect or None, page_ids, ANSWER_BYTES // 4
                ),
                "total": total,
                "truncated": cut,
                "next_cursor": f"{scope}:{offset + shown}" if cut and shown else None,
            }
            | freshness
        )

    return fit_page(build_page, len(candidates))


def grouped_findings(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """Group canonical findings by pair and cause, optionally split by observed binding."""
    if stored_verdict(db) is None:
        raise ValueError(NO_VERDICT)
    try:
        group_by = FindingGroup(text_arg(args, FindingFilter.GROUP_BY))
    except ValueError:
        raise ValueError("invalid group_by: expected pair_cause or pair_binding") from None
    by_binding = group_by is FindingGroup.PAIR_BINDING
    binding = "observed_binding" if by_binding else "NULL"
    condition, params = finding_where(args)
    limit, cursor = number_arg(args, "limit", 25, 100), text_arg(args, "cursor", "")
    scope = cursor_scope(
        snap,
        text_arg(args, "rule", ""),
        text_arg(args, "component", ""),
        text_arg(args, "consumer", ""),
        text_arg(args, "provider", ""),
        text_arg(args, "cause", ""),
        group_by,
    )
    groups = db.execute(
        "WITH sites AS (SELECT id,finding_id AS finding,"
        "source_component AS consumer,target_component AS provider,"
        f"coalesce(cause,'') AS cause,{binding} AS observed,rule "
        f"FROM violation WHERE {condition}),"
        "ranked AS (SELECT *,row_number() OVER (PARTITION BY consumer,provider,cause,observed "
        "ORDER BY id) AS position FROM sites) "
        "SELECT consumer,provider,cause,count(*) AS cnt,json_group_array(DISTINCT rule),"
        "observed,json_group_array(finding) FILTER (WHERE position<=5) "
        "FROM ranked GROUP BY consumer,provider,cause,observed "
        "ORDER BY cnt DESC,consumer,provider,cause,observed",
        params,
    ).fetchall()
    total_groups = len(groups)
    offset = parse_cursor(cursor, scope, total_groups, "findings")
    total_findings = sum(int(row[3]) for row in groups)
    freshness = snapshot_freshness(db, root, current, digests)
    page_groups: list[Row] = []
    for cons, prov, cause_val, cnt, rules_json, observed, samples in groups[
        offset : offset + limit
    ]:
        page_groups.append(
            {
                "consumer": cons if isinstance(cons, str) else None,
                "provider": prov if isinstance(prov, str) else None,
                "cause": cause_val,
                "count": cnt,
                **({"observed_binding": observed} if by_binding else {}),
                "sample_finding_ids": [key for key in json.loads(samples) if key],
                "rule_ids": sorted(json.loads(rules_json)),
            }
        )

    def render_page(shown: int) -> Row:
        items = page_groups[:shown]
        rules = sorted({str(r) for item in items for r in cast("list[str]", item["rule_ids"])})
        marks = ",".join("?" * len(rules))
        text = (
            dict(db.execute(f"SELECT rule,text FROM rationale WHERE rule IN ({marks})", rules))
            if rules
            else {}
        )
        cut = offset + shown < total_groups
        return {
            "snapshot": snap,
            **freshness,
            "group_by": group_by,
            "items": items,
            "rationales": {rule: untrusted_text(text[rule]) for rule in rules if rule in text},
            "total": total_groups,
            "total_findings": total_findings,
            "truncated": cut,
            "next_cursor": f"{scope}:{offset + shown}" if cut and shown else None,
        }

    return bounded(fit_page(render_page, len(page_groups)))


def scoped_gaps(
    db: sqlite3.Connection,
    site_ev_ids: set[str],
    owned_modules: set[str],
    component: str,
    consumer: str,
) -> list[Row]:
    """Query indexed `gap` rows matching scoped sites, modules, or components."""
    clauses, params = list[str](), list[str]()
    if site_ev_ids:
        clauses.append(
            "EXISTS (SELECT 1 FROM json_each(body_json,'$.evidence_ids') "
            "WHERE value IN (SELECT value FROM json_each(?)))"
        )
        params.append(json.dumps(sorted(site_ev_ids)))
    if owned_modules:
        clauses.append(
            "EXISTS (SELECT 1 FROM json_each(body_json,'$.subjects') "
            "WHERE value IN (SELECT value FROM json_each(?)))"
        )
        params.append(json.dumps(sorted(owned_modules)))
    if not clauses:
        for name in (component, consumer):
            if name:
                clauses.append("subject LIKE ?")
                params.append(f"%{name}%")
    if not clauses and not (component or consumer):
        clauses.append("1=1")
    if not clauses:
        return []
    rows = db.execute(
        f"SELECT id, body_json FROM gap WHERE ({' OR '.join(clauses)}) AND kind!='rule_unknown' ORDER BY id",
        params,
    )
    return [json.loads(raw) | {"gap_row_id": str(gid)} for gid, raw in rows]
