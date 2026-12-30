# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the findings that Core published for two retained verification runs (AD-3623)."""

from __future__ import annotations

import json
from dataclasses import dataclass
from heapq import nsmallest
from pathlib import Path

from ...exchange.core_frame import Status
from ...exchange.core_schema import frame_variants
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES
from ..records.rows import ArtifactKind, read_artifact
from ..snapshot.store import open_snapshot
from .finding_match import (
    MATCH_GROUPS,
    PAGE_MAX,
    classify_unmatched,
    finding_example,
    gaps_digest,
    pack_examples,
    page_group,
)
from .projections import ProjectionCache

_EXAMPLES = 5
_VERDICTS = frame_variants("Conformity")
_STATES = frame_variants("CollectionState")
_CAUTION = (
    "A missing ID does not prove a fix. Check the rules, coverage, gaps and evidence in both "
    "saved runs. Neither run establishes the state of the working tree now."
)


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
        gaps_digest(gaps),
        eval_build,
        rule_statuses,
        _unknown_kinds(result.get("unknown")),
    )


def _group(ids: set[str], findings: dict[str, Row], budget: int) -> Row:
    items = [finding_example(findings[identity]) for identity in nsmallest(_EXAMPLES, ids)]
    return pack_examples(items, len(ids), budget)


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
    if limit is not None and (type(limit) is not int or not (1 <= limit <= PAGE_MAX)):
        raise ValueError(f"limit must be an integer between 1 and {PAGE_MAX}")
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
    )
    if group is not None:
        ordered = {
            "newly_reported": [finding_example(new[i]) for i in sorted(new_only)],
            "no_longer_reported": [finding_example(old[i]) for i in sorted(old_only)],
            "persisting": [finding_example(new[i]) for i in sorted(common)],
            "moved": matched.moved,
            "ambiguous_matches": matched.ambiguous,
        }
        return page_group(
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
            caution=_CAUTION,
        )
    response = runs | {
        "status": "available",
        "previous": before.summary,
        "current": after.summary,
        "coverage_changed": changed,
        "gaps_changed": gaps_changed,
        "engine_changed": engine_changed,
        "contract_revision_changed": rev_changed,
        "unmatched_new_count": len(matched.unmatched_new_ids),
        "unmatched_old_count": len(matched.unmatched_old_ids),
        "caution": _CAUTION,
    }
    groups = {
        "newly_reported": (new_only, new),
        "no_longer_reported": (old_only, old),
        "persisting": (common, new),
    }
    extra = {"moved": matched.moved, "ambiguous_matches": matched.ambiguous}
    # Reserve room for all five counts before adding examples. Never cut an ID or a location.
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
        response[key] = pack_examples(rows[:_EXAMPLES], len(rows), budget)
    return response
