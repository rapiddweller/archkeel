# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Show the core's file size measurements from the self-check frame (AD-1870)."""

from typing import NotRequired, TypedDict

AT_LIMIT_LISTED = 30


class FileSizes(TypedDict):
    max_lines: int
    lines: dict[str, int]
    unreadable: list[str]
    listing_error: NotRequired[str]


def sizes(inventory: dict[str, FileSizes]) -> list[str]:
    """Summarize counts from the self-contracts, which all use one limit."""
    limits = {row["max_lines"] for row in inventory.values()}
    if len(limits) != 1:
        return ["size (measured): unavailable", "  next: read the file size rules in the frame."]
    limit = next(iter(limits))
    near_limit = limit * 9 // 10
    counted = {path: count for row in inventory.values() for path, count in row["lines"].items()}
    over = sorted(path for path, count in counted.items() if count > limit)
    near = [path for path, count in counted.items() if near_limit <= count <= limit]
    full = sorted(path for path in near if counted[path] == limit)
    partial = any(row["unreadable"] or "listing_error" in row for row in inventory.values())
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
    if partial:
        lines.append("  next: restore each missing source input.")
    elif over:
        lines.append("  next: look for a responsibility boundary in each file over the budget.")
    else:
        lines.append("  next: review each file at the budget before adding code.")
    return lines
