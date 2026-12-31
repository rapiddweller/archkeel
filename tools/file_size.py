# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Summarize file sizes from the self-check frame (AD-1870)."""

from typing import Any, Literal, NotRequired, TypedDict

AT_LIMIT_LISTED = 30
SELECTION_LISTED = 14


class FileSizes(TypedDict):
    max_lines: int
    unit: NotRequired[Literal["file", "selection"]]
    lines: dict[str, int]
    unreadable: list[str]
    listing_error: NotRequired[str]


def sizes(
    inventory: dict[str, FileSizes],
    details: dict[str, list[dict[str, object]]],
    violations: dict[str, int],
) -> list[str]:
    """Show the counts from the self-contracts, which use the same limit."""
    # Older frames omit the unit and contain only file limits.
    inventory = {
        rule: row
        for rule, row in inventory.items()
        if isinstance(row, dict) and row.get("unit", "file") == "file"
    }
    limits = {row["max_lines"] for row in inventory.values()}
    if len(limits) != 1:
        return ["size (measured): unavailable", "  next: read the file size rules in the frame."]
    limit = next(iter(limits))
    near_limit = limit * 9 // 10
    counted = {path: count for row in inventory.values() for path, count in row["lines"].items()}
    findings = [row for rule in inventory for row in details.get(rule, [])]
    over = sorted({str(row["source"]) for row in findings})
    near = [path for path, count in counted.items() if near_limit <= count <= limit]
    full = sorted(path for path in near if counted[path] == limit)
    missing_sources = any(row["unreadable"] or "listing_error" in row for row in inventory.values())
    missing_findings = any(
        len(details.get(rule, [])) < violations.get(rule, 0) for rule in inventory
    )
    partial = missing_sources or missing_findings
    scope = ", partial" if partial else ""
    lines = [f"size (measured{scope}, limit {limit}): {len(over)} files over it"]
    lines += [f"  over: {path} ({counted[path]} lines)" for path in over[:3]]
    if len(over) > 3:
        lines.append(f"  and {len(over) - 3} more")
    named = ", ".join(full[:AT_LIMIT_LISTED]) or "none"
    more = f" and {len(full) - AT_LIMIT_LISTED} more" if len(full) > AT_LIMIT_LISTED else ""
    lines.append(
        f"  {len(near)} files at {near_limit} to {limit} lines; "
        f"{len(full)} at {limit}: {named}{more}"
    )
    if missing_sources:
        lines.append("  next: restore each missing source input.")
    elif missing_findings:
        lines.append("  next: inspect the full findings.")
    elif over:
        lines.append("  next: look for a responsibility boundary in each file over the budget.")
    else:
        lines.append("  next: review each file at the budget before adding code.")
    return lines


def render_selection_comparison(
    comparison: dict[str, Any], *, max_lines: int | None = None
) -> list[str]:
    """Render the single comparison owner's selection-delta report without recomputing metrics."""
    rows: list[dict[str, Any]] = list(comparison.get("rules") or [])
    if not rows:
        return []
    growth = int(comparison.get("growth_warnings") or 0)
    incomplete = int(comparison.get("incomplete") or 0)
    incompatible = int(comparison.get("incompatible") or 0)
    header = (
        f"selection sizes (base vs head): {len(rows)} rules, "
        f"{growth} growth warnings, {incomplete} incomplete, {incompatible} incompatible"
    )
    if max_lines is not None and max_lines <= 0:
        return []
    if max_lines is not None and max_lines == 1:
        return [header]
    row_limit = SELECTION_LISTED
    if max_lines is not None:
        # Reserve one line for header and, when rows remain hidden, one for `and N more`.
        available = max_lines - 1
        row_limit = min(row_limit, available if len(rows) <= available else max(0, available - 1))
    lines = [header]
    for row in rows[:row_limit]:
        rule = row["rule"]
        status = row["status"]
        if status in ("incomplete", "incompatible"):
            lines.append(f"  {rule}: {status.upper()} ({row.get('reason', 'unspecified')})")
            continue
        marker = " GROWTH WARNING" if status == "growth" else ""
        gross = ""
        if "gross_added" in row:
            renames = row.get("pure_renames", 0)
            gross = f" gross +{row['gross_added']}/-{row['gross_deleted']} (renames {renames})"
        lines.append(
            f"  {rule}: {row['base_total']} -> {row['head_total']} "
            f"(net {row['net_delta']:+d}, headroom {row['headroom']:+d}){gross}{marker}"
        )
    if len(rows) > row_limit:
        lines.append(f"  and {len(rows) - row_limit} more")
    return lines
