# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The published verification result of a snapshot: the key `verification` of the stored frame."""

from __future__ import annotations

import json
import sqlite3
from collections import OrderedDict
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from threading import Lock
from typing import Any, cast

from .cli.core_topology import TargetHolds
from .explorer.snapshot.store import SnapshotIdentity
from .explorer_filters import require_component, require_window_cursor
from .explorer_finding import cursor_scope, located_finding, parse_cursor, with_source_references
from .explorer_records import _records, record_object
from .explorer_source import Row, _number, _text
from .explorer_verdict import (
    ANSWER_BYTES,
    NO_VERDICT,
    Freshness,
    bounded,
    finding_where,
    has_table,
    snapshot_freshness,
    stored_verdict,
    untrusted_text,
)
from .explorer_verification_projection import (
    read_target_holds,
    result_rows,
    result_slots,
    target_row,
)
from .explorer_window_guidance import PAGE_GUIDANCE, guided

_BIG_ROW = ANSWER_BYTES // 4
_Projection = tuple[Row | None, Row | None, TargetHolds | None]


def _load_verification_projection(db: sqlite3.Connection) -> _Projection:
    """Read the authoritative `verification` and `rule_rationales` sections of the stored frame."""
    row = db.execute("SELECT document FROM frame").fetchone()
    document = json.loads(row[0]) if row is not None else {}
    if not isinstance(document, dict):
        return None, None, None
    published = document.get("verification")
    stated = document.get("rule_rationales")
    return (
        published if isinstance(published, dict) else None,
        stated if isinstance(stated, dict) else None,
        read_target_holds(document),
    )


@dataclass(frozen=True, slots=True)
class VerificationProjectionCache:
    """Cache immutable snapshot projections; the SQLite frame remains authoritative."""

    max_entries: int = 4
    _entries: OrderedDict[tuple[Path, int, int, int, int], _Projection] = field(
        default_factory=OrderedDict
    )
    _lock: Lock = field(default_factory=Lock)

    def get_or_load(self, path: Path, db: sqlite3.Connection) -> _Projection:
        """Return the cached verification projection for `path`, loading from `frame` on miss."""
        resolved = path.resolve()
        stat = resolved.stat()
        key = (resolved, stat.st_dev, stat.st_ino, stat.st_mtime_ns, stat.st_size)
        with self._lock:
            cached = self._entries.get(key)
            if cached is not None:
                self._entries.move_to_end(key)
                return cached
        loaded = _load_verification_projection(db)
        with self._lock:
            self._entries[key] = loaded
            self._entries.move_to_end(key)
            while len(self._entries) > self.max_entries:
                self._entries.popitem(last=False)
        return loaded


def read_verification(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
    *,
    path: Path | None = None,
    cache: VerificationProjectionCache | None = None,
) -> Row:
    """The `verification` key of the stored frame, paged by row. Nothing is counted or decided here.

    `kind` is `current` only when the inputs of the snapshot match the tree now; any other
    snapshot is `historical`. A snapshot without the key (a Discovery) says `discovery`, no verdict.
    """
    published, stated, holds = (
        cache.get_or_load(path, db)
        if cache is not None and path is not None
        else _load_verification_projection(db)
    )
    freshness = snapshot_freshness(db, root, current, digests)
    if published is None:
        return {"snapshot": snapshot, "kind": "discovery", "verification": None} | freshness
    row_text, _, part_text = (_text(args, "cursor", "0") or "0").partition(":")
    start, offset = int(row_text), int(part_text or 0)
    limit = _number(args, "limit", 25, 200)
    if args.get("gap_order") == "located_first" and isinstance(gaps := published.get("gaps"), list):
        published = published | {
            "gaps": sorted(gaps, key=lambda gap: not record_object(gap).get("locations"))
        }
    slots: list[tuple[str, str | None] | None] = list(result_slots(published))
    if holds:
        slots.append(None)
    # Older snapshots lack the evaluated contract revision and remain historical.
    revision = published.get("revision")
    named = revision.get("contract_revision") if isinstance(revision, dict) else None
    identity_known = isinstance(named, str) and bool(named.strip())
    fresh = freshness["freshness"] == Freshness.FRESH
    kind = "current" if fresh and identity_known else "historical"

    def rows_of(slot: tuple[str, str | None] | None, count: int) -> list[Any]:
        if slot is None:
            assert holds is not None
            return [target_row(db, hold) for hold in holds.items[start : start + count]]
        found = result_rows(published, slot)[start : start + count]
        if slot in {("gaps", None), ("access_causes", None)}:
            return [
                with_source_references(db, row) if isinstance(row, dict) else row for row in found
            ]
        return [located_finding(db, row) for row in found] if slot == ("findings", None) else found

    # A row over this size is sent in parts: the text of the row is cut, not its structure, so a
    # list at any depth of the row stays whole after the parts are joined again.
    big = [
        json.dumps(row)
        for slot in slots
        for row in rows_of(slot, 1)
        if len(json.dumps(row)) > _BIG_ROW
    ]

    def answer(rows: int, size: int = 0) -> Row:
        """`rows` rows from `start`; with `size`, each big row at `start` is cut into parts."""
        page = dict(published)
        topology = {}
        names: set[str] = set()
        for slot in slots:
            found = rows_of(slot, rows)
            if size:
                found = [
                    {
                        "row_part": {
                            "offset": offset,
                            "text": json.dumps(row)[offset : offset + size],
                        }
                    }
                    if len(json.dumps(row)) > _BIG_ROW
                    else row
                    for row in found
                    if offset == 0 or len(json.dumps(row)) > _BIG_ROW
                ]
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
        rest = size and any(len(text) > offset + size for text in big)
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

    # A page over the byte budget is cut to fewer rows; the cursor names the next row. A row that
    # is alone over the budget comes in parts; the cursor `row:offset` names the next part.
    if not offset:
        rows = limit
        candidate = answer(rows)
        while not fits(candidate) and rows > 1:
            rows //= 2
            candidate = answer(rows)
        if fits(candidate):
            return candidate
    size = max((len(text) for text in big), default=1)
    candidate = answer(1, size)
    while not fits(candidate) and size > 1:
        size //= 2
        candidate = answer(1, size)
    return bounded(candidate)


def _window_location_ids(value: object, valid: Mapping[str, object], found: set[str]) -> None:
    """Collect every location id referenced by evidence or locations fields inside one window."""
    if isinstance(value, dict):
        for key, item in value.items():
            if key in {"evidence", "evidence_ids", "locations"}:
                if isinstance(item, str) and item in valid:
                    found.add(item)
                elif isinstance(item, list):
                    for entry in item:
                        if isinstance(entry, str) and entry in valid:
                            found.add(entry)
            elif isinstance(item, (dict, list)):
                _window_location_ids(item, valid, found)
    elif isinstance(value, list):
        for item in value:
            _window_location_ids(item, valid, found)


def _compact_scoped_coverage(raw: object, page_ids: set[str]) -> list[Row]:
    """Summarize scoped coverage without unbounded file lists or source observations."""
    entries: list[Row] = []
    for item in _records(raw):
        raw_gaps = item.get("gap_ids")
        gap_ids = (
            [gid for gid in raw_gaps if isinstance(gid, str)] if isinstance(raw_gaps, list) else []
        )
        kept_gaps = [gid for gid in gap_ids if gid in page_ids] if page_ids else gap_ids[:25]
        summary: Row = {
            key: item[key]
            for key in (
                "part",
                "producer",
                "snapshot",
                "source_digest",
                "roots",
                "states",
                "linked",
            )
            if key in item
        }
        if isinstance(selected := item.get("selected_files"), list):
            summary["selected_files_count"] = len(selected)
        if isinstance(inputs := item.get("inputs"), list):
            summary["inputs_count"] = len(inputs)
        summary["gap_ids"] = kept_gaps
        summary["gap_count"] = len(gap_ids)
        entries.append(summary)
    return entries


def _bound_aux(value: object, page_ids: set[str], budget: int) -> object:
    """Keep auxiliary window metadata compact when a frame holds thousands of entries."""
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


def read_windows(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    result: Row,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """Serve one byte-bounded page of published windows with only page-referenced locations."""
    document = record_object(json.loads(db.execute("SELECT document FROM frame").fetchone()[0]))
    component = _text(args, "component", "")
    cursor = _text(args, "cursor", "")
    limit = _number(args, "limit", 50, 200)
    require_component(db, component)
    require_window_cursor(cursor)
    total = 0
    matches: list[tuple[str, Row]] = []
    for rule, windows in record_object(document.get("windows", {})).items():
        for window in _records(windows):
            assignment = record_object(window["component"])
            if not component or (
                assignment.get("kind") == "assigned" and assignment.get("component_id") == component
            ):
                total += 1
                key = json.dumps([rule, _text(window, "id")], separators=(",", ":"))
                if key > cursor:
                    matches.append((key, {"rule": rule, "window": window}))
    matches.sort(key=lambda item: item[0])
    all_locations = record_object(document.get("locations", {}))
    all_gaps = list(_records(document.get("collection_gaps")))
    freshness = snapshot_freshness(db, root, current, digests)

    def build_page(shown: int) -> Row:
        page_items = guided([item for _, item in matches[:shown]], document)
        page_ids = {
            win_id
            for item in page_items
            if isinstance(win := item.get("window"), dict)
            and isinstance(win_id := win.get("id"), str)
        }
        loc_ids: set[str] = set()
        for item in page_items:
            _window_location_ids(item, all_locations, loc_ids)
        page_locations = {key: all_locations[key] for key in sorted(loc_ids)}
        page_gaps = [gap for gap in all_gaps if gap.get("id") in page_ids]
        cut = shown < len(matches)
        return (
            result
            | {
                "items": page_items,
                "options": PAGE_GUIDANCE,
                "locations": page_locations,
                "scoped_coverage": _compact_scoped_coverage(document.get("coverage"), page_ids),
                "collection_gaps": page_gaps,
                "collection_gaps_total": len(all_gaps),
                "premises": _bound_aux(document.get("premises"), page_ids, ANSWER_BYTES // 4),
                "rust_indirect_calls": _bound_aux(
                    document.get("rust_indirect_calls"), page_ids, ANSWER_BYTES // 4
                ),
                "total": total,
                "truncated": cut,
                "next_cursor": matches[shown - 1][0] if cut and shown else None,
            }
            | freshness
        )

    return _shrink_to_budget(build_page, min(limit, len(matches)))


def _shrink_to_budget(render: Callable[[int], Row], start_shown: int) -> Row:
    """Render the most items that fit within `ANSWER_BYTES`; halving left half the page unused."""
    low, high = min(1, start_shown), start_shown
    while low < high:
        middle = (low + high + 1) // 2
        if len(json.dumps(render(middle)).encode()) <= ANSWER_BYTES:
            low = middle
        else:
            high = middle - 1
    return render(low)


def grouped_findings(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """Group canonical findings by `(consumer, provider, cause)` with bounded sample IDs."""
    if stored_verdict(db) is None:
        raise ValueError(NO_VERDICT)
    group_by = _text(args, "group_by", "")
    if group_by != "pair_cause":
        raise ValueError("invalid group_by: expected '' or 'pair_cause'")
    condition, params = finding_where(args)
    limit, cursor = _number(args, "limit", 25, 100), _text(args, "cursor", "")
    scope = cursor_scope(
        snap,
        _text(args, "rule", ""),
        _text(args, "component", ""),
        _text(args, "consumer", ""),
        _text(args, "provider", ""),
        _text(args, "cause", ""),
        group_by,
    )
    groups = db.execute(
        "SELECT json_extract(body,'$.source_component') AS consumer,"
        "json_extract(body,'$.target_component') AS provider,"
        "coalesce(json_extract(body,'$.cause'),'') AS cause,"
        "count(*) AS cnt,json_group_array(DISTINCT rule) AS rules_json "
        f"FROM violation WHERE {condition} GROUP BY consumer,provider,cause "
        "ORDER BY cnt DESC,coalesce(consumer,''),coalesce(provider,''),cause",
        params,
    ).fetchall()
    total_groups = len(groups)
    offset = parse_cursor(cursor, scope, total_groups, "findings")
    total_findings = sum(int(row[3]) for row in groups)
    freshness = snapshot_freshness(db, root, current, digests)
    page_groups: list[Row] = []
    for cons, prov, cause_val, cnt, rules_json in groups[offset : offset + limit]:
        samples = db.execute(
            f"SELECT json_extract(body,'$.id') FROM violation WHERE {condition} "
            "AND json_extract(body,'$.source_component') IS ? "
            "AND json_extract(body,'$.target_component') IS ? "
            "AND coalesce(json_extract(body,'$.cause'),'')=? ORDER BY id LIMIT 5",
            (*params, cons, prov, cause_val),
        ).fetchall()
        page_groups.append(
            {
                "consumer": cons if isinstance(cons, str) else None,
                "provider": prov if isinstance(prov, str) else None,
                "cause": str(cause_val),
                "count": int(str(cnt)),
                "sample_finding_ids": [
                    str(r[0]) for r in samples if isinstance(r[0], str) and r[0]
                ],
                "rule_ids": sorted(
                    str(r) for r in json.loads(str(rules_json)) if isinstance(r, str)
                ),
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
            "group_by": "pair_cause",
            "items": items,
            "rationales": {rule: untrusted_text(text[rule]) for rule in rules if rule in text},
            "total": total_groups,
            "total_findings": total_findings,
            "truncated": cut,
            "next_cursor": f"{scope}:{offset + shown}" if cut and shown else None,
        }

    return bounded(_shrink_to_budget(render_page, len(page_groups)))


def scoped_gaps(
    db: sqlite3.Connection,
    site_ev_ids: set[str],
    owned_modules: set[str],
    component: str,
    consumer: str,
) -> list[Row]:
    """Query indexed `gap` rows matching scoped sites, modules, or components."""
    if not has_table(db, "gap"):
        return []
    clauses, params = list[str](), list[str]()
    if site_ev_ids:
        clauses.append(
            "EXISTS (SELECT 1 FROM json_each(body,'$.evidence_ids') "
            "WHERE value IN (SELECT value FROM json_each(?)))"
        )
        params.append(json.dumps(sorted(site_ev_ids)))
    if owned_modules:
        clauses.append(
            "EXISTS (SELECT 1 FROM json_each(body,'$.subjects') "
            "WHERE value IN (SELECT value FROM json_each(?)))"
        )
        params.append(json.dumps(sorted(owned_modules)))
    if not clauses:
        for name in (component, consumer):
            if name:
                clauses.append("json_extract(body,'$.subject') LIKE ?")
                params.append(f"%{name}%")
    if not clauses and not (component or consumer):
        clauses.append("1=1")
    if not clauses:
        return []
    # Every matching gap can affect a site. Limit the reply only after classification.
    rows = db.execute(f"SELECT id,body FROM gap WHERE {' OR '.join(clauses)} ORDER BY id", params)
    return [json.loads(raw) | {"gap_row_id": str(gid)} for gid, raw in rows]
