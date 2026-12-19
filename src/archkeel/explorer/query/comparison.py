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
from ..records.rows import ArtifactKind, has_table, read_artifact
from ..snapshot.store import open_snapshot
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
        if read_artifact(db)["kind"] != ArtifactKind.VERIFICATION or not (
            has_table(db, "frame") or has_table(db, "snapshot_meta")
        ):
            return "This snapshot has no verification frame."
        result = cache.for_snapshot(path).verification(db).published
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
    coverage = result.get("coverage")
    summary["coverage"] = coverage[:_EXAMPLES] if isinstance(coverage, list) else None
    summary["coverage_truncated"] = isinstance(coverage, list) and len(coverage) > _EXAMPLES
    return _Published(summary, findings, _streams(coverage))


def _group(ids: set[str], findings: dict[str, Row], budget: int) -> Row:
    examples = []
    for identity in nsmallest(_EXAMPLES, ids):
        row = findings[identity]
        locations = row.get("locations")
        first = locations[0] if isinstance(locations, list) and locations else None
        example = {key: row.get(key) for key in ("id", "rule", "source", "target")}
        example["location"] = first
        size = len(json.dumps(example).encode()) + 2
        if size <= budget:
            examples.append(example)
            budget -= size
    return {"count": len(ids), "examples": examples, "truncated": len(examples) < len(ids)}


def compare_verification(
    current: Path, previous: Path | None, *, cache: ProjectionCache | None = None
) -> Row:
    """Read both snapshots once. Bound examples independently from the full finding counts."""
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
    changed: bool | None = None
    if before.summary["scope"] != after.summary["scope"]:
        changed = True
    elif before.streams is not None and after.streams is not None:
        changed = before.streams != after.streams
    response = runs | {
        "status": "available",
        "previous": before.summary,
        "current": after.summary,
        "coverage_changed": changed,
        "caution": _CAUTION,
    }
    groups = {
        "newly_reported": (new.keys() - old.keys(), new),
        "no_longer_reported": (old.keys() - new.keys(), old),
        "persisting": (common, new),
    }
    # Reserve room for all three counts before adding examples. Never cut an ID or a location.
    for key, (ids, _) in groups.items():
        response[key] = {"count": len(ids), "examples": [], "truncated": False}
    budget = (ANSWER_BYTES - len(json.dumps(response).encode())) // len(groups)
    if budget < 0:
        return runs | {
            "status": "not_available",
            "reason": "Run summaries exceed the answer limit.",
        }
    for key, (ids, findings) in groups.items():
        response[key] = _group(ids, findings, budget)
    return response
