# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the findings that Core published for two retained verification runs (AD-3623)."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from dataclasses import dataclass
from heapq import nsmallest
from pathlib import Path

from ...exchange.core_frame import Status
from ...exchange.core_schema import frame_variants
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, cursor_scope, parse_cursor
from ..records.rows import ArtifactKind, read_artifact
from ..snapshot.store import open_snapshot
from .finding_match import MATCH_GROUPS, classify_unmatched, evidence_ids, valid_location
from .projections import ProjectionCache

_EXAMPLES = 5
_PAGE_DEFAULT = 50
_PAGE_MAX = 200
_OBSERVED_FIELDS = tuple(
    (
        "value max metric unit limit_scope cause observed_binding "
        "contract_declaration members path locations evidence"
    ).split()
)
_VERDICTS = frame_variants("Conformity")
_STATES = frame_variants("CollectionState")
_CAUTION = (
    "A missing ID does not prove a fix. Check the rules, coverage, gaps and evidence in both "
    "saved runs. Neither run establishes the state of the working tree now."
)


def _load_enclosing_symbols(
    db: sqlite3.Connection, findings: dict[str, Row]
) -> dict[str, tuple[str, ...] | None]:
    """Map each finding ID to its narrowest unique published enclosing element per location."""
    paths: set[str] = set()
    for row in findings.values():
        locs = row.get("locations")
        if isinstance(locs, list):
            for loc in locs:
                if isinstance(loc, dict) and isinstance(p := loc.get("path"), str) and p:
                    paths.add(p)
    spans: dict[str, list[tuple[int, int, str, str]]] = {}
    if paths:
        # Functions can store path=NULL on element while keeping spans in declaration_evidence.
        for name, kind, body_end_line, raw_body in db.execute(
            "SELECT name, kind, body_end_line, body FROM element "
            "WHERE kind IN ('function', 'method', 'class')"
        ):
            if not isinstance(name, str) or not name:
                continue
            try:
                body = json.loads(raw_body) if raw_body else {}
            except (TypeError, ValueError):
                continue
            de = body.get("declaration_evidence") if isinstance(body, dict) else None
            if not isinstance(de, list):
                continue
            for entry in de:
                if not isinstance(entry, dict) or (entry_path := entry.get("path")) not in paths:
                    continue
                begin = entry.get("line")
                end = entry.get("end_line") if entry.get("end_line") is not None else body_end_line
                if type(begin) is int and type(end) is int and 1 <= begin <= end:
                    spans.setdefault(entry_path, []).append((begin, end, str(kind), name))
    resolved: dict[str, tuple[str, ...] | None] = {}
    for fid, row in findings.items():
        locs = row.get("locations")
        if not isinstance(locs, list) or not locs:
            resolved[fid] = None
            continue
        names: list[str] = []
        ok = True
        for loc in locs:
            if (
                not isinstance(loc, dict)
                or not isinstance(p := loc.get("path"), str)
                or type(line := loc.get("line")) is not int
            ):
                ok = False
                break
            hits = [s for s in spans.get(p, ()) if s[0] <= line <= s[1]]
            if not hits:
                ok = False
                break
            best = min(s[1] - s[0] for s in hits)
            narrow = {(s[2], s[3]) for s in hits if s[1] - s[0] == best}
            if len(narrow) != 1:
                ok = False
                break
            kind, name = next(iter(narrow))
            names.append(f"{kind}:{name}")
        resolved[fid] = tuple(names) if ok else None
    return resolved


@dataclass(frozen=True)
class _Published:
    summary: Row
    findings: dict[str, Row]
    streams: dict[str | None, Row] | None
    contract_revision: str
    gaps_digest: str
    eval_build: str | None
    rule_statuses: dict[str, str]
    unknown_kinds: dict[str, str]
    rule_holds: dict[str, tuple[tuple[str, str | None, str, int], ...]]
    enclosing_symbols: dict[str, tuple[str, ...] | None]


def _unknown_kinds(rows: object) -> dict[str, str]:
    kinds: dict[str, str] = {}
    if not isinstance(rows, list):
        return kinds
    for row in rows:
        if not isinstance(row, dict):
            continue
        rule = row.get("rule")
        why = row.get("why")
        if isinstance(rule, str) and rule and isinstance(why, str) and why:
            kinds[rule] = why
    return kinds


def _streams(coverage: object) -> dict[str | None, Row] | None:
    """Compare the published streams by part independent of the order of the parts."""
    if not isinstance(coverage, list) or not coverage:
        return None
    streams: dict[str | None, Row] = {}
    for row in coverage:
        if not isinstance(row, dict) or not isinstance(states := row.get("states"), dict):
            return None
        part = row.get("part")
        if part is not None and not isinstance(part, str):
            return None
        if part in streams or not all(
            states.get(key) in _STATES for key in ("source", "windows", "source_calls")
        ):
            return None
        streams[part] = states
    return streams


def _published(path: Path, cache: ProjectionCache) -> _Published | str:
    with open_snapshot(path) as db:
        if read_artifact(db)["kind"] != ArtifactKind.VERIFICATION:
            return "This snapshot has no verification frame."
        result = cache.for_snapshot(path).verification(db).published
        meta_row = db.execute("SELECT eval_build FROM snapshot_meta WHERE complete=1").fetchone()
        raw_build = meta_row[0] if meta_row else None
        eval_build = raw_build.strip() if isinstance(raw_build, str) and raw_build.strip() else None
        rule_statuses = {
            str(rid): str(st) for rid, st in db.execute("SELECT id, status FROM rule_verdict")
        }
        holds_raw: dict[str, list[tuple[str, str | None, str, int]]] = {}
        for h_rule, h_cause, h_detail, h_gaps_json, h_gaps_total in db.execute(
            "SELECT rule, cause, detail, gap_ids_json, gap_ids_total FROM rule_hold"
        ):
            holds_raw.setdefault(str(h_rule), []).append(
                (str(h_cause), h_detail, str(h_gaps_json), int(h_gaps_total))
            )
        rule_holds = {r: tuple(sorted(items, key=repr)) for r, items in holds_raw.items()}
        raw_findings = result.get("findings") if result else None
        finding_rows = {
            row["id"]: row
            for row in (raw_findings if isinstance(raw_findings, list) else ())
            if isinstance(row, dict) and isinstance(row.get("id"), str) and row["id"].strip()
        }
        enclosing = _load_enclosing_symbols(db, finding_rows)
    if not result or result.get("mode") != ArtifactKind.VERIFICATION:
        return "This snapshot has no published verification."
    revision = result.get("revision")
    name = revision.get("contract_revision") if isinstance(revision, dict) else None
    if not isinstance(name, str) or not name.strip():
        return "The evaluated contract revision is unknown."
    for key in ("findings", "gaps"):
        rows = result.get(key)
        count = result.get(f"{key}_count")
        if not isinstance(rows, list) or type(count) is not int or count != len(rows):
            return f"The published {key} are incomplete."
    counts = result.get("counts")
    if result.get("status") not in _VERDICTS or not isinstance(result.get("scope"), str):
        return "The verification summary is incomplete."
    if not isinstance(counts, dict) or not all(
        type(counts.get(word)) is int and counts[word] >= 0 for word in _VERDICTS
    ):
        return "Rule counts are incomplete."
    findings: dict[str, Row] = {}
    # The violation table uses row numbers. Only the finding in the frame has a Core ID.
    rows = result["findings"]
    assert isinstance(rows, list)
    for row in rows:
        identity = row.get("id") if isinstance(row, dict) else None
        if not isinstance(identity, str) or not identity.strip() or identity in findings:
            return "A finding ID is missing or ambiguous."
        if (
            row.get("status") != Status.FAIL
            or not isinstance(row.get("rule"), str)
            or not row["rule"]
        ):
            return "A finding has no rule or invalid status."
        findings[identity] = row
    summary = {
        key: result[key]
        for key in ("status", "scope", "revision", "counts", "findings_count", "gaps_count")
    }
    summary["eval_build"] = eval_build
    coverage = result.get("coverage")
    summary["coverage"] = coverage[:_EXAMPLES] if isinstance(coverage, list) else None
    summary["coverage_truncated"] = isinstance(coverage, list) and len(coverage) > _EXAMPLES
    gaps = result["gaps"]
    assert isinstance(gaps, list)
    return _Published(
        summary,
        findings,
        _streams(coverage),
        name,
        _gaps_digest(gaps),
        eval_build,
        rule_statuses,
        _unknown_kinds(result.get("unknown")),
        rule_holds,
        enclosing,
    )


def _gaps_digest(gaps: list[object]) -> str:
    """Hash published gap rows independent of order so equal counts cannot hide changed gaps."""
    canonical = sorted(json.dumps(gap, sort_keys=True, separators=(",", ":")) for gap in gaps)
    return hashlib.sha256("\n".join(canonical).encode()).hexdigest()


def _finding_example(row: Row) -> Row:
    raw_locs = row.get("locations")
    locs = [valid_location(loc) for loc in raw_locs] if isinstance(raw_locs, list) else []
    first = locs[0] if locs else None
    example = {key: row.get(key) for key in ("id", "rule", "source", "target")}
    example["location"] = first
    example["locations"] = locs
    example["locations_count"] = len(locs)
    example["evidence"] = evidence_ids(row)
    return example


def _persisting_example(old_row: Row, new_row: Row) -> tuple[Row, bool]:
    example = _finding_example(new_row)
    changed_fields = [
        field
        for field in _OBSERVED_FIELDS
        if json.dumps(old_row.get(field), sort_keys=True, separators=(",", ":"))
        != json.dumps(new_row.get(field), sort_keys=True, separators=(",", ":"))
    ]
    example["changed"] = bool(changed_fields)
    if changed_fields:
        example["changed_fields"] = changed_fields
        example["previous_values"] = {field: old_row.get(field) for field in changed_fields}
        example["current_values"] = {field: new_row.get(field) for field in changed_fields}
    return example, bool(changed_fields)


def _ambiguous_summary(rows: list[Row]) -> Row:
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


def _pack_examples(items: list[Row], total: int, budget: int) -> Row:
    examples: list[Row] = []
    for example in items:
        size = len(json.dumps(example).encode()) + 2
        if size <= budget:
            examples.append(example)
            budget -= size
    return {"count": total, "examples": examples, "truncated": len(examples) < total}


def _page_group(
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
) -> Row:
    runs: Row = {"snapshot": snapshot, "previous_snapshot": previous_snapshot}
    page_size = _PAGE_DEFAULT if limit is None else limit
    scope = cursor_scope(snapshot, "comparison", previous_snapshot, group, before_rev, after_rev)
    total = len(rows)
    offset = parse_cursor(cursor, scope, total, group)
    base = runs | {
        "status": "available",
        "group": group,
        "total": total,
        "coverage_changed": coverage_changed,
        "contract_revision_changed": contract_revision_changed,
        "caution": _CAUTION,
        "items": [],
        "next_cursor": None,
    }
    remaining = ANSWER_BYTES - len(json.dumps(base).encode()) - 32
    items: list[Row] = []
    for item in rows[offset : offset + page_size]:
        size = len(json.dumps(item).encode()) + 2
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


def _group(ids: set[str], findings: dict[str, Row], budget: int) -> Row:
    items = [_finding_example(findings[identity]) for identity in nsmallest(_EXAMPLES, ids)]
    return _pack_examples(items, len(ids), budget)


def compare_verification(
    current: Path,
    previous: Path | None,
    *,
    cache: ProjectionCache | None = None,
    group: str | None = None,
    cursor: str = "",
    limit: int | None = None,
) -> Row:
    """Read both snapshots once. Bound examples independently from the full finding counts."""
    if group is not None and group not in MATCH_GROUPS:
        raise ValueError(f"unknown comparison group: {group}")
    if group is None and (cursor != "" or limit is not None):
        raise ValueError("cursor and limit require group")
    if limit is not None and (type(limit) is not int or not (1 <= limit <= _PAGE_MAX)):
        raise ValueError(f"limit must be an integer between 1 and {_PAGE_MAX}")
    runs: Row = {
        "snapshot": current.stem,
        "previous_snapshot": previous.stem if previous is not None else None,
    }
    if previous is None:
        return runs | {"status": "not_available", "reason": "No previous run. Rescan to compare."}
    projections = cache or ProjectionCache()
    before = _published(previous, projections)
    if isinstance(before, str):
        return runs | {"status": "not_available", "reason": "Previous run. " + before}
    after = _published(current, projections)
    if isinstance(after, str):
        return runs | {"status": "not_available", "reason": "Current run. " + after}
    old, new = before.findings, after.findings
    common = old.keys() & new.keys()
    if any(old[key].get("rule") != new[key].get("rule") for key in common):
        return runs | {"status": "not_available", "reason": "A finding ID names different rules."}
    gaps_changed = before.gaps_digest != after.gaps_digest
    changed: bool | None = None
    if before.summary["scope"] != after.summary["scope"] or gaps_changed:
        changed = True
    elif before.streams is not None and after.streams is not None:
        changed = before.streams != after.streams
    engine_changed: bool | None = (
        before.eval_build != after.eval_build
        if before.eval_build is not None and after.eval_build is not None
        else None
    )
    engine_one_sided_unknown = (before.eval_build is None) != (after.eval_build is None)
    before_rev = before.contract_revision
    after_rev = after.contract_revision
    rev_changed = before_rev != after_rev
    rule_holds_changed = before.rule_holds != after.rule_holds
    old_only, new_only = old.keys() - new.keys(), new.keys() - old.keys()
    matched = classify_unmatched(
        old_only,
        new_only,
        old,
        new,
        contract_revision_changed=rev_changed,
        coverage_changed=changed,
        engine_changed=engine_changed,
        engine_one_sided_unknown=engine_one_sided_unknown,
        before_rule_statuses=before.rule_statuses,
        after_rule_statuses=after.rule_statuses,
        before_unknown_kinds=before.unknown_kinds,
        after_unknown_kinds=after.unknown_kinds,
        before_rule_holds=before.rule_holds,
        after_rule_holds=after.rule_holds,
        old_enclosing=before.enclosing_symbols,
        new_enclosing=after.enclosing_symbols,
    )
    persisting_rows = [_persisting_example(old[i], new[i]) for i in sorted(common)]
    persisting_changed_count = sum(1 for _, changed_item in persisting_rows if changed_item)
    if group is not None:
        ordered = {
            "newly_reported": [_finding_example(new[i]) for i in sorted(new_only)],
            "no_longer_reported": [_finding_example(old[i]) for i in sorted(old_only)],
            "persisting": [row for row, _ in persisting_rows],
            "moved": matched.moved,
            "id_changed": matched.id_changed,
            "ambiguous_matches": matched.ambiguous,
        }
        return _page_group(
            current.stem,
            previous.stem,
            group,
            ordered[group],
            cursor,
            limit,
            before_rev=before_rev,
            after_rev=after_rev,
            coverage_changed=changed,
            contract_revision_changed=rev_changed,
        )
    response = runs | {
        "status": "available",
        "previous": before.summary,
        "current": after.summary,
        "coverage_changed": changed,
        "gaps_changed": gaps_changed,
        "rule_holds_changed": rule_holds_changed,
        "engine_changed": engine_changed,
        "contract_revision_changed": rev_changed,
        "unmatched_new_count": len(matched.unmatched_new_ids),
        "unmatched_old_count": len(matched.unmatched_old_ids),
        "persisting_changed_count": persisting_changed_count,
        "ambiguous_summary": _ambiguous_summary(matched.ambiguous),
        "caution": _CAUTION,
    }
    groups = {
        "newly_reported": (new_only, new),
        "no_longer_reported": (old_only, old),
    }
    persisting_summary = [r for r, ch in persisting_rows if ch] + [
        r for r, ch in persisting_rows if not ch
    ]
    extra = {
        "persisting": persisting_summary,
        "moved": matched.moved,
        "id_changed": matched.id_changed,
        "ambiguous_matches": matched.ambiguous,
    }
    # Reserve room for all six counts before adding examples. Never cut an ID or a location.
    for key, (ids, _) in groups.items():
        response[key] = {"count": len(ids), "examples": [], "truncated": False}
    for key, rows in extra.items():
        response[key] = {"count": len(rows), "examples": [], "truncated": False}
    budget = (ANSWER_BYTES - len(json.dumps(response).encode())) // (len(groups) + len(extra))
    if budget < 0:
        return runs | {
            "status": "not_available",
            "reason": "Run summaries exceed the answer limit.",
        }
    for key, (ids, findings) in groups.items():
        response[key] = _group(ids, findings, budget)
    for key, rows in extra.items():
        response[key] = _pack_examples(rows[:_EXAMPLES], len(rows), budget)
    return response
