# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Report job durations and enforce the optional end-to-end PR pipeline budget (AD-341, AD-1251).

The input is one JSON job on each line, as `gh api .../attempts/<n>/jobs --jq '.jobs[]'` writes
it. The aggregate job that runs this tool is not complete yet, so it is not in the table. When
`--run-created-at` and `--budget-minutes` are given, the report includes end-to-end wall time
from run creation through the latest completed job, queue wait separately, and cache state.
"""

import argparse
import json
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path


@dataclass(frozen=True, slots=True)
class Job:
    name: str
    queue: float
    run: float
    completed_at: str = ""


def _minutes(start: str, end: str) -> float:
    return (datetime.fromisoformat(end) - datetime.fromisoformat(start)).total_seconds() / 60


def complete_jobs(lines: Sequence[str]) -> list[Job]:
    """The jobs that started and completed, the longest first."""
    jobs = []
    for line in lines:
        if not line.strip():
            continue
        job = json.loads(line)
        if job.get("started_at") and job.get("completed_at"):
            jobs.append(
                Job(
                    job["name"],
                    _minutes(job["created_at"], job["started_at"]),
                    _minutes(job["started_at"], job["completed_at"]),
                    job["completed_at"],
                )
            )
    return sorted(jobs, key=lambda job: (-job.run, job.name))


def end_to_end_minutes(
    jobs: Sequence[Job], run_created_at: str | None, *, measured_at: str | None = None
) -> float | None:
    """Minutes from run start until the later of the last job end or `measured_at`."""
    if not run_created_at or (not jobs and not measured_at):
        return None
    ends = [job.completed_at for job in jobs if job.completed_at]
    if measured_at:
        ends.append(measured_at)
    if not ends:
        return None
    latest = max(ends, key=datetime.fromisoformat)
    return _minutes(run_created_at, latest)


def report(
    jobs: Sequence[Job],
    *,
    run_created_at: str | None = None,
    measured_at: str | None = None,
    budget_minutes: float | None = None,
    cache_state: str | None = None,
) -> str:
    """Return the Markdown table of the job times and optional budget status."""
    if not jobs:
        return "No complete job.\n"
    header = (
        f"Critical path without queue: {jobs[0].run:.1f} min. "
        f"Longest queue: {max(job.queue for job in jobs):.1f} min."
    )
    lines = [header]
    wall = end_to_end_minutes(jobs, run_created_at, measured_at=measured_at)
    if wall is not None and run_created_at is not None:
        ends = [j.completed_at for j in jobs if j.completed_at]
        if measured_at:
            ends.append(measured_at)
        latest = max(ends, key=datetime.fromisoformat)
        meta = (
            f"Event: {run_created_at}. Last job completed: {latest}. "
            f"Wall time (incl. queue): {wall:.1f} min."
        )
        if cache_state:
            meta += f" Core cache: {cache_state}."
        if budget_minutes is not None:
            status = "PASS" if wall <= budget_minutes else "OVER BUDGET"
            meta += f" Budget: {budget_minutes:.1f} min ({status})."
        lines.append(meta)
    elif cache_state:
        lines.append(f"Core cache: {cache_state}.")
    lines.extend(
        [
            "",
            "| Job | Run (min) | Queue (min) |",
            "|---|---:|---:|",
            *(f"| {job.name} | {job.run:.1f} | {job.queue:.1f} |" for job in jobs),
        ]
    )
    return "\n".join(lines) + "\n"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--summary", type=Path, help="append the table to this file")
    parser.add_argument("--run-created-at", help="ISO-8601 workflow run or attempt start timestamp")
    parser.add_argument(
        "--measured-at", help="ISO-8601 gate measurement timestamp (defaults to now with --enforce)"
    )
    parser.add_argument("--budget-minutes", type=float, help="end-to-end wall-time budget")
    parser.add_argument("--cache-state", help="cache status label (e.g. hit, miss, skipped)")
    parser.add_argument(
        "--enforce",
        action="store_true",
        help="exit non-zero when end-to-end wall time exceeds --budget-minutes",
    )
    args = parser.parse_args(argv)
    # Read stdin first so pipe wait time counts toward the enforced end-to-end budget.
    jobs = complete_jobs(sys.stdin.read().splitlines())
    measured_at = args.measured_at
    if measured_at is None and args.enforce:
        measured_at = datetime.now(UTC).isoformat().replace("+00:00", "Z")
    table = report(
        jobs,
        run_created_at=args.run_created_at,
        measured_at=measured_at,
        budget_minutes=args.budget_minutes,
        cache_state=args.cache_state,
    )
    print(table, end="")
    if args.summary is not None:
        with args.summary.open("a", encoding="utf-8") as summary:
            summary.write(table)
    wall = end_to_end_minutes(jobs, args.run_created_at, measured_at=measured_at)
    if args.enforce and args.budget_minutes is not None:
        if wall is None:
            print(
                "::error::Cannot enforce budget: missing run timestamp or complete jobs.",
                file=sys.stderr,
            )
            return 1
        if wall > args.budget_minutes:
            print(
                f"::error::PR pipeline wall time {wall:.1f} min exceeds budget "
                f"{args.budget_minutes:.1f} min.",
                file=sys.stderr,
            )
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
