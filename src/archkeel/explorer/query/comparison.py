# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the findings that Core published for two retained verification runs (AD-3623)."""

from __future__ import annotations

import hashlib
import json
from collections.abc import Mapping
from dataclasses import dataclass
from heapq import nsmallest
from pathlib import Path
from typing import Literal, NotRequired, TypedDict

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


def _gaps_digest(gaps: list[object]) -> str:
    """Hash published gap rows independent of order so equal counts cannot hide changed gaps."""
    canonical = sorted(json.dumps(gap, sort_keys=True, separators=(",", ":")) for gap in gaps)
    return hashlib.sha256("\n".join(canonical).encode()).hexdigest()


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
    gaps = result["gaps"]
    assert isinstance(gaps, list)
    return _Published(summary, findings, _streams(coverage), name, _gaps_digest(gaps))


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


class SelectionDelta(TypedDict):
    """Comparison of one AD-4557 selection limit between two self-check frames."""

    rule: str
    status: Literal["ok", "growth", "incompatible", "incomplete"]
    reason: NotRequired[str]
    max_lines: NotRequired[int]
    base_total: NotRequired[int]
    head_total: NotRequired[int]
    net_delta: NotRequired[int]
    headroom: NotRequired[int]
    gross_added: NotRequired[int]
    gross_deleted: NotRequired[int]
    pure_renames: NotRequired[int]
    top_added: NotRequired[list[tuple[str, int, int]]]


class SelectionComparison(TypedDict):
    """Authoritative comparison of all `unit: selection` limits across two frames."""

    base_sha: str | None
    head_sha: str | None
    rules: list[SelectionDelta]
    growth_warnings: int
    incomplete: int
    incompatible: int


def _selection_entry_valid(entry: object) -> bool:
    if not isinstance(entry, dict):
        return False
    max_lines = entry.get("max_lines")
    lines = entry.get("lines")
    unreadable = entry.get("unreadable")
    return (
        type(max_lines) is int
        and max_lines >= 0
        and isinstance(lines, dict)
        and bool(lines)
        and all(isinstance(k, str) and type(v) is int and v >= 0 for k, v in lines.items())
        and isinstance(unreadable, list)
        and not unreadable
        and not entry.get("listing_error")
    )


def _selector_signature(rule_def: object) -> object | None:
    if not isinstance(rule_def, dict):
        return None
    unit = rule_def.get("unit")
    metric = rule_def.get("metric")
    source = rule_def.get("source")
    if (
        unit != "selection"
        or not isinstance(metric, str)
        or not metric
        or not isinstance(source, dict)
    ):
        return None
    include = source.get("include")
    if not isinstance(include, list) or not include or not all(isinstance(x, str) for x in include):
        return None
    return (unit, metric, source)


def _parse_git_numstat(
    numstat_output: str, selected: set[str]
) -> tuple[int, int, int, list[tuple[str, int, int]]]:
    """Summarize gross additions/deletions and pure renames from `git diff -M --numstat -z`."""
    added_total = 0
    deleted_total = 0
    pure_renames = 0
    per_file: list[tuple[str, int, int]] = []
    tokens = numstat_output.split("\0")
    i = 0
    while i < len(tokens):
        entry = tokens[i]
        i += 1
        if not entry:
            continue
        parts = entry.split("\t", 2)
        if len(parts) != 3:
            continue
        raw_added, raw_deleted, raw_path = parts
        if raw_path == "":
            if i + 1 >= len(tokens):
                break
            old_path, new_path = tokens[i], tokens[i + 1]
            i += 2
            matched = old_path in selected or new_path in selected
            label = f"{old_path} => {new_path}"
            is_rename = True
        else:
            matched = raw_path in selected
            label = raw_path
            is_rename = False
        if not matched or not raw_added.isdigit() or not raw_deleted.isdigit():
            continue
        added, deleted = int(raw_added), int(raw_deleted)
        if is_rename and added == 0 and deleted == 0:
            pure_renames += 1
            continue
        added_total += added
        deleted_total += deleted
        if added > 0:
            per_file.append((label, added, deleted))
    per_file.sort(key=lambda item: (-item[1], item[0]))
    return added_total, deleted_total, pure_renames, per_file[:5]


def compare_selection_sizes(
    head_file_sizes: Mapping[str, object],
    base_file_sizes: Mapping[str, object] | None,
    *,
    head_sha: str | None = None,
    base_sha: str | None = None,
    head_selectors: Mapping[str, object] | None = None,
    base_selectors: Mapping[str, object] | None = None,
    git_numstat: str | None = None,
    git_numstat_unavailable: bool = False,
) -> SelectionComparison:
    """Compare AD-4557 `unit: selection` limits using published `file_sizes` as the sole owner.

    Missing bases, missing rules, unreadable files, listing errors, or unavailable Git history
    report `incomplete` rather than zero growth (Q20). Changed selectors report `incompatible`.
    Pass raw `git diff -M --numstat -z` text so `shell-query` never launches a process.
    """
    head_sel = {
        rule: entry
        for rule, entry in head_file_sizes.items()
        if isinstance(entry, dict) and entry.get("unit") == "selection"
    }
    base_sel = {
        rule: entry
        for rule, entry in (base_file_sizes or {}).items()
        if isinstance(entry, dict) and entry.get("unit") == "selection"
    }
    declared_selection_rules = {
        rule
        for mapping in (head_selectors, base_selectors)
        if mapping is not None
        for rule, rule_def in mapping.items()
        if isinstance(rule_def, dict) and rule_def.get("unit") == "selection"
    }
    all_rules = sorted(head_sel.keys() | base_sel.keys() | declared_selection_rules)
    results: list[SelectionDelta] = []
    growth_warnings = 0
    incomplete = 0
    incompatible = 0
    for rule in all_rules:
        if base_file_sizes is None:
            results.append({"rule": rule, "status": "incomplete", "reason": "missing base frame"})
            incomplete += 1
            continue
        base_any = base_file_sizes.get(rule)
        head_any = head_file_sizes.get(rule)
        base_entry = base_sel.get(rule)
        head_entry = head_sel.get(rule)
        if (
            isinstance(base_any, dict)
            and isinstance(head_any, dict)
            and base_any.get("unit") != head_any.get("unit")
        ):
            results.append({"rule": rule, "status": "incompatible", "reason": "unit changed"})
            incompatible += 1
            continue
        if base_entry is None and head_entry is None:
            results.append(
                {
                    "rule": rule,
                    "status": "incomplete",
                    "reason": "rule absent in both frames",
                }
            )
            incomplete += 1
            continue
        if base_entry is None or head_entry is None:
            results.append(
                {
                    "rule": rule,
                    "status": "incomplete",
                    "reason": "rule absent in base frame"
                    if base_entry is None
                    else "rule absent in head frame",
                }
            )
            incomplete += 1
            continue
        if not _selection_entry_valid(base_entry) or not _selection_entry_valid(head_entry):
            results.append(
                {"rule": rule, "status": "incomplete", "reason": "unreadable or listing error"}
            )
            incomplete += 1
            continue
        if head_selectors is None or base_selectors is None:
            results.append(
                {"rule": rule, "status": "incomplete", "reason": "missing selector evidence"}
            )
            incomplete += 1
            continue
        base_def = _selector_signature(base_selectors.get(rule))
        head_def = _selector_signature(head_selectors.get(rule))
        if base_def is None or head_def is None:
            results.append(
                {"rule": rule, "status": "incomplete", "reason": "missing selector definition"}
            )
            incomplete += 1
            continue
        if base_def != head_def:
            results.append({"rule": rule, "status": "incompatible", "reason": "selector changed"})
            incompatible += 1
            continue
        # A budget change leaves the measured files comparable. Use the new budget for headroom.
        base_lines: dict[str, int] = base_entry["lines"]
        head_lines: dict[str, int] = head_entry["lines"]
        base_total = sum(base_lines.values())
        head_total = sum(head_lines.values())
        net_delta = head_total - base_total
        max_lines: int = head_entry["max_lines"]
        row: SelectionDelta = {
            "rule": rule,
            "status": "growth" if net_delta > 0 else "ok",
            "max_lines": max_lines,
            "base_total": base_total,
            "head_total": head_total,
            "net_delta": net_delta,
            "headroom": max_lines - head_total,
        }
        if net_delta > 0:
            growth_warnings += 1
        if git_numstat_unavailable:
            row["status"] = "incomplete"
            row["reason"] = "git diff unavailable"
            incomplete += 1
            if net_delta > 0:
                growth_warnings -= 1
        elif git_numstat is not None:
            selected = base_lines.keys() | head_lines.keys()
            added, deleted, renames, top_added = _parse_git_numstat(git_numstat, selected)
            row["gross_added"] = added
            row["gross_deleted"] = deleted
            row["pure_renames"] = renames
            row["top_added"] = top_added
        results.append(row)
    return {
        "base_sha": base_sha,
        "head_sha": head_sha,
        "rules": results,
        "growth_warnings": growth_warnings,
        "incomplete": incomplete,
        "incompatible": incompatible,
    }
