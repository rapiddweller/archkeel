# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bound and paginate comparison responses within the Explorer answer limit."""

from __future__ import annotations

import json

from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, cursor_scope, parse_cursor

_PAGE_DEFAULT = 50
_AMBIGUOUS_MEMBER_KEYS = frozenset(("old_ids", "old_locations", "new_ids", "new_locations"))


def _json_size(value: object) -> int:
    return len(json.dumps(value).encode())


def pack_examples(items: list[Row], total: int, budget: int) -> Row:
    """Keep whole examples that fit within the byte budget without truncating a row."""
    examples: list[Row] = []
    for example in items:
        size = _json_size(example) + 2
        if size <= budget:
            examples.append(example)
            budget -= size
    return {"count": total, "examples": examples, "truncated": len(examples) < total}


def ambiguous_summary(rows: list[Row]) -> Row:
    """Break ambiguous groups into one-sided and two-sided counts without implying a fix."""
    old_only_groups = new_only_groups = both_groups = 0
    old_only_findings = new_only_findings = both_old = both_new = 0
    for row in rows:
        raw_o, raw_n = row.get("old_count"), row.get("new_count")
        o_cnt = raw_o if type(raw_o) is int else 0
        n_cnt = raw_n if type(raw_n) is int else 0
        if o_cnt and n_cnt:
            both_groups += 1
            both_old += o_cnt
            both_new += n_cnt
        elif o_cnt:
            old_only_groups += 1
            old_only_findings += o_cnt
        elif n_cnt:
            new_only_groups += 1
            new_only_findings += n_cnt
    return {
        "groups": len(rows),
        "old_only_groups": old_only_groups,
        "new_only_groups": new_only_groups,
        "both_sides_groups": both_groups,
        "old_only_findings": old_only_findings,
        "new_only_findings": new_only_findings,
        "both_sides_old_findings": both_old,
        "both_sides_new_findings": both_new,
    }


def _chunk_row(
    meta: Row,
    bucket_index: int,
    chunk_index: int,
    chunks_total: int,
    old_offset: int,
    new_offset: int,
    old_ids: list[object],
    old_locs: list[object],
    new_ids: list[object],
    new_locs: list[object],
) -> Row:
    return meta | {
        "bucket_index": bucket_index,
        "chunk_index": chunk_index,
        "chunks_total": chunks_total,
        "old_offset": old_offset,
        "new_offset": new_offset,
        "old_ids": old_ids,
        "old_locations": old_locs,
        "new_ids": new_ids,
        "new_locations": new_locs,
    }


def _split_ambiguous_bucket(row: Row, bucket_index: int, budget: int) -> list[Row]:
    """Split an oversized ambiguity bucket into consecutive member-slice rows, or keep unsplit."""
    old_ids = row.get("old_ids")
    old_locs = row.get("old_locations")
    new_ids = row.get("new_ids")
    new_locs = row.get("new_locations")
    if (
        not isinstance(old_ids, list)
        or not isinstance(old_locs, list)
        or not isinstance(new_ids, list)
        or not isinstance(new_locs, list)
        or len(old_ids) != len(old_locs)
        or len(new_ids) != len(new_locs)
    ):
        return [row]
    n_old, n_new = len(old_ids), len(new_ids)
    max_chunks = n_old + n_new
    if max_chunks == 0:
        return [row]
    meta = {k: v for k, v in row.items() if k not in _AMBIGUOUS_MEMBER_KEYS}
    # Measure the skeleton with worst-case digit counts so final indices never grow a chunk.
    skeleton = _chunk_row(
        meta, bucket_index, max_chunks - 1, max_chunks, n_old, n_new, [], [], [], []
    )
    base_size = _json_size(skeleton)
    if base_size > budget:
        return [row]

    old_costs = [_json_size(old_ids[i]) + _json_size(old_locs[i]) for i in range(n_old)]
    new_costs = [_json_size(new_ids[i]) + _json_size(new_locs[i]) for i in range(n_new)]

    slices: list[tuple[int, int, int, int]] = []
    o_pos = n_pos = 0
    while o_pos < n_old or n_pos < n_new:
        o_start, n_start = o_pos, n_pos
        used = base_size
        while o_pos < n_old:
            sep = 4 if o_pos > o_start else 0  # ", " in both old_ids and old_locations
            if used + sep + old_costs[o_pos] > budget:
                break
            used += sep + old_costs[o_pos]
            o_pos += 1
        while o_pos == n_old and n_pos < n_new:
            sep = 4 if n_pos > n_start else 0  # ", " in both new_ids and new_locations
            if used + sep + new_costs[n_pos] > budget:
                break
            used += sep + new_costs[n_pos]
            n_pos += 1
        if o_pos == o_start and n_pos == n_start:
            # A single member cannot fit even alone; keep unsplit so paging reports not_available.
            return [row]
        slices.append((o_start, o_pos, n_start, n_pos))

    total_chunks = len(slices)
    return [
        _chunk_row(
            meta,
            bucket_index,
            idx,
            total_chunks,
            o_start,
            n_start,
            old_ids[o_start:o_end],
            old_locs[o_start:o_end],
            new_ids[n_start:n_end],
            new_locs[n_start:n_end],
        )
        for idx, (o_start, o_end, n_start, n_end) in enumerate(slices)
    ]


def _expand_ambiguous_rows(rows: list[Row], base: Row, scope: str) -> list[Row]:
    """Expand oversized ambiguity buckets deterministically before cursor pagination."""
    # Each chunk consumes at least one member, so sum(max(1, n_old + n_new)) bounds total rows.
    max_total = sum(
        max(1, len(o) + len(n))
        if isinstance(o := r.get("old_ids"), list) and isinstance(n := r.get("new_ids"), list)
        else 1
        for r in rows
    )
    envelope = base | {"total": max_total, "next_cursor": f"{scope}:{max_total}"}
    budget = ANSWER_BYTES - _json_size(envelope)
    if budget <= 0:
        return rows
    expanded: list[Row] = []
    for bucket_index, row in enumerate(rows):
        if _json_size(row) <= budget:
            expanded.append(row)
        else:
            expanded.extend(_split_ambiguous_bucket(row, bucket_index, budget))
    return expanded


def page_group(
    snapshot: str,
    previous_snapshot: str,
    group: str,
    rows: list[Row],
    cursor: str,
    limit: int | None,
    *,
    before_rev: str,
    after_rev: str,
    coverage_changed: bool | None,
    contract_revision_changed: bool,
    caution: str,
) -> Row:
    """Return one bounded page for a comparison group, chunking oversized ambiguity buckets."""
    runs: Row = {"snapshot": snapshot, "previous_snapshot": previous_snapshot}
    page_size = _PAGE_DEFAULT if limit is None else limit
    scope = cursor_scope(snapshot, "comparison", previous_snapshot, group, before_rev, after_rev)
    base = runs | {
        "status": "available",
        "group": group,
        "total": len(rows),
        "coverage_changed": coverage_changed,
        "contract_revision_changed": contract_revision_changed,
        "caution": caution,
        "items": [],
        "next_cursor": None,
    }
    if group == "ambiguous_matches":
        rows = _expand_ambiguous_rows(rows, base, scope)
    total = len(rows)
    base["total"] = total
    offset = parse_cursor(cursor, scope, total, group)
    # Budget against the longest cursor string so adding next_cursor cannot exceed ANSWER_BYTES.
    envelope = base | {"next_cursor": f"{scope}:{total}"}
    remaining = ANSWER_BYTES - _json_size(envelope)
    items: list[Row] = []
    for item in rows[offset : offset + page_size]:
        size = _json_size(item) + (2 if items else 0)
        if size > remaining:
            break
        items.append(item)
        remaining -= size
    if not items and offset < total:
        return runs | {"status": "not_available", "reason": "Row exceeds the answer limit."}
    next_offset = offset + len(items)
    base["items"] = items
    base["next_cursor"] = f"{scope}:{next_offset}" if next_offset < total else None
    return base
