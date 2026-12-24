# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Markdown rows of the performance history: one row for each project and mode of a commit.

A cell holds the median of the runs and, in brackets, the smallest and the largest value. A run
without a value names its reason and the count, for example `refused 1/3`.
"""

from __future__ import annotations

import statistics
from collections import Counter
from collections.abc import Sequence
from enum import Enum

from tools.bench.session import STAGES, Scan, Session


class Missing(Enum):
    NO_ANSWER = "no answer"
    REFUSED = "refused"
    NOT_AVAILABLE = "not available"
    NOT_RUN = "not run"
    FAILED = "scan failed"


Value = float | Missing

HEADER = (
    "| Date | Commit | Project | Mode | Load 1 min | Initialize (s) | First definition (s) "
    "| First caller (s) | Startup check (s) | Base scan (s) | Code scan (s) "
    "| Peak memory (MB) | Index on disk (MB) |"
)
RULE = "|---" * HEADER.count(" | ") + "|---|"
MB = 2**20


def cell(values: Sequence[Value], digits: int) -> str:
    numbers = [v for v in values if not isinstance(v, Missing)]
    gaps = Counter(v for v in values if isinstance(v, Missing))
    if not numbers and len(gaps) == 1:
        return next(iter(gaps)).value
    parts = []
    if numbers:
        median = statistics.median(numbers)
        parts.append(f"{median:.{digits}f} [{min(numbers):.{digits}f}–{max(numbers):.{digits}f}]")
    parts += [f"{reason.value} {count}/{len(values)}" for reason, count in gaps.items()]
    return "; ".join(parts)


def answer(session: Session, seconds: float | None) -> Value:
    if seconds is not None:
        return seconds
    return Missing.REFUSED if session.refused is not None else Missing.NO_ANSWER


def stage(session: Session, name: str) -> Value:
    """A stage time; `not run` when the scan skipped the stage, for example on a warm start."""
    if session.refused is not None:
        return Missing.REFUSED
    if session.caller is None or session.scan is Scan.RUNNING:
        return Missing.NO_ANSWER
    if session.scan is None:
        return Missing.NOT_AVAILABLE
    if session.scan is Scan.FAILED:
        return Missing.FAILED
    seconds = session.stages[name]
    return Missing.NOT_RUN if seconds is None else seconds


def row(date: str, commit: str, sessions: Sequence[Session]) -> str:
    """One row for the runs of one project and mode."""
    first = sessions[0]
    columns = [
        cell([s.load for s in sessions], 2),
        cell([answer(s, s.initialize) for s in sessions], 2),
        cell([answer(s, s.definition) for s in sessions], 2),
        cell([answer(s, s.caller) for s in sessions], 2),
        *(cell([stage(s, name) for s in sessions], 2) for name in STAGES),
        cell([s.peak_rss_bytes / MB for s in sessions], 0),
        cell([s.index_bytes / MB for s in sessions], 0),
    ]
    return f"| {date} | {commit} | {first.project} | {first.mode} | " + " | ".join(columns) + " |"


def table(date: str, commit: str, sessions: Sequence[Session]) -> str:
    """The header and one row for each project and mode, in the order of measurement."""
    groups: dict[tuple[str, str], list[Session]] = {}
    for s in sessions:
        groups.setdefault((s.project, s.mode), []).append(s)
    return "\n".join([HEADER, RULE, *(row(date, commit, group) for group in groups.values())])
