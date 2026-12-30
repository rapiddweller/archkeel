# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare AD-4557 selection size limits across two self-check frames."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Literal, NotRequired, TypedDict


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
