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
from collections.abc import Callable, Sequence
from enum import Enum
from typing import NamedTuple

from tools.bench.session import Reading, Scan, Session, Stage


class Missing(Enum):
    NO_ANSWER = "no answer"
    REFUSED = "refused"
    NOT_AVAILABLE = "not available"
    NOT_RUN = "not run"
    FAILED = "scan failed"
    UNREADABLE = "timings unreadable"


Value = float | Missing

HEADER = (
    "| Date | Commit | Project | Mode | Load 1 min | Initialize (s) | First definition (s) "
    "| First call search (s) | Startup check (start) (s) | Base scan (start) (s) "
    "| Startup check (code query) (s) | Base scan (code query) (s) | Code scan (s) "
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


def stage(session: Session, reading: Reading | None, read: bool, name: Stage) -> Value:
    """A stage time of one scan. `read`: the server reported this scan, perhaps as `null`."""
    if reading is None:
        if session.caller is None:
            return Missing.REFUSED if session.refused is not None else Missing.NO_ANSWER
        return Missing.NOT_RUN if read else Missing.NOT_AVAILABLE
    gap = {
        Scan.RUNNING: Missing.NO_ANSWER,
        Scan.FAILED: Missing.FAILED,
        Scan.UNREADABLE: Missing.UNREADABLE,
    }.get(reading.scan)
    if gap is not None:
        return gap
    seconds = reading.stages[name]
    return Missing.NOT_RUN if seconds is None else seconds


class Read(NamedTuple):
    """One scan of the session, and whether the server reported it."""

    reading: Callable[[Session], Reading | None]
    reported: Callable[[Session], bool]


# `scan_timings.start`: absent before #3043.
START = Read(lambda s: s.start, lambda s: s.has_start)
# `scan_timings.last` when it differs from `start`; none: the first code query reused the index.
CODE_QUERY = Read(lambda s: s.code, lambda s: s.timings)
STAGE_COLUMNS = (
    (START, Stage.STARTUP_CHECK),
    (START, Stage.BASE_SCAN),
    (CODE_QUERY, Stage.STARTUP_CHECK),
    (CODE_QUERY, Stage.BASE_SCAN),
    (CODE_QUERY, Stage.CODE_SCAN),
)


def stage_cell(sessions: Sequence[Session], read: Read, name: Stage) -> str:
    text = cell([stage(s, read.reading(s), read.reported(s), name) for s in sessions], 2)
    if name is not Stage.BASE_SCAN:
        return text
    readings = (read.reading(s) for s in sessions)
    layers = sorted({layer for r in readings if r is not None for layer in r.base_layers})
    return f"{text} ({', '.join(layers)})" if layers else text


def row(date: str, commit: str, sessions: Sequence[Session]) -> str:
    """One row for the runs of one project and mode."""
    first = sessions[0]
    columns = [
        cell([s.load for s in sessions], 2),
        cell([answer(s, s.initialize) for s in sessions], 2),
        definition_cell(sessions),
        cell([answer(s, s.caller) for s in sessions], 2),
        *(stage_cell(sessions, read, name) for read, name in STAGE_COLUMNS),
        cell([s.peak_rss_bytes / MB for s in sessions], 0),
        cell([s.index_bytes / MB for s in sessions], 0),
    ]
    return f"| {date} | {commit} | {first.project} | {first.mode} | " + " | ".join(columns) + " |"


def definition_cell(sessions: Sequence[Session]) -> str:
    """The first definition times, with the index state of each answer (AD-4463)."""
    text = cell([answer(s, s.definition) for s in sessions], 2)
    states = sorted({s.definition_state for s in sessions if s.definition_state is not None})
    return f"{text} ({', '.join(states)})" if states else text


def summary(date: str, commit: str, sessions: Sequence[Session]) -> str:
    """One line for reading the history over commits: the load range and the ArchKeel cold
    first definition."""
    loads = [s.load for s in sessions]
    key = [s for s in sessions if (s.project, s.mode) == ("archkeel", "cold")]
    return (
        f"**{date} · {commit} · load {min(loads):.2f}–{max(loads):.2f} · "
        f"ArchKeel cold first definition {definition_cell(key) if key else 'not measured'} s**"
    )


def table(date: str, commit: str, sessions: Sequence[Session]) -> str:
    """The summary line, the header and one row for each project and mode, in measured order."""
    groups: dict[tuple[str, str], list[Session]] = {}
    for s in sessions:
        groups.setdefault((s.project, s.mode), []).append(s)
    rows = [HEADER, RULE, *(row(date, commit, group) for group in groups.values())]
    return "\n".join([summary(date, commit, sessions), "", *rows])
