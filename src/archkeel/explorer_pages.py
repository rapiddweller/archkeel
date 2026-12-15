# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Enforce the response size limit for bounded Explorer queries."""

import json
from collections.abc import Callable

ANSWER_BYTES = 16 * 1024
OVERSIZED = "verdict data exceed the snapshot answer limit; use archkeel validate --json"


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
