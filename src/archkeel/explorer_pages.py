# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Enforce the response size limit for bounded Explorer queries."""

import hashlib
import json
from collections.abc import Callable

ANSWER_BYTES = 16 * 1024
OVERSIZED = "verdict data exceed the snapshot answer limit; use archkeel validate --json"


def cursor_scope(snapshot: str, *parts: object) -> str:
    """Build the cursor scope for a snapshot and query."""
    payload = json.dumps([snapshot, *parts], separators=(",", ":")).encode()
    return hashlib.sha256(payload).hexdigest()[:16]


def parse_cursor(cursor: str, scope: str, total: int, label: str) -> int:
    """Read an offset from a cursor for the expected scope."""
    if not cursor:
        return 0
    head, sep, tail = cursor.partition(":")
    if sep != ":" or head != scope or not tail.isascii() or not tail.isdecimal():
        raise ValueError(f"stale or invalid {label} cursor for this snapshot and scope")
    offset = int(tail)
    if offset >= total:
        raise ValueError(f"stale or invalid {label} cursor for this snapshot and scope")
    return offset


def bounded(answer: dict[str, object]) -> dict[str, object]:
    """Reject an answer that exceeds the response limit."""
    if len(json.dumps(answer).encode()) > ANSWER_BYTES:
        raise ValueError(OVERSIZED)
    return answer


def fit_page(render: Callable[[int], dict[str, object]], start_shown: int) -> dict[str, object]:
    """Keep at least one result when available so the caller can advance or reject the row."""
    low, high = min(1, start_shown), start_shown
    best = None
    while low < high:
        middle = (low + high + 1) // 2
        candidate = render(middle)
        if len(json.dumps(candidate).encode()) <= ANSWER_BYTES:
            low = middle
            best = candidate
        else:
            high = middle - 1
    return best if best is not None else render(low)
