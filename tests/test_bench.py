# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`make bench`: the history row, its statistics, and the refusals (no build, no server)."""

from __future__ import annotations

import asyncio
import dataclasses
import fcntl
import json
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any

import pytest

from tools.bench import run
from tools.bench.history import HEADER, RULE, Missing, cell, table
from tools.bench.session import (
    Process,
    Reply,
    Scan,
    Session,
    answers,
    builds,
    first_answer,
    read_stages,
)

MB = 2**20


def session(mode: str, run_: int, **values: Any) -> Session:
    record = Session(
        "httpx",
        mode,
        run_,
        initialize=0.4,
        definition=1.0 + run_,
        caller=2.0 + run_,
        scan=Scan.FINISHED,
        stages={"startup_check": 0.1, "base_scan": 0.5, "code_scan": None},
        peak_rss_bytes=100 * MB,
        index_bytes=10 * MB,
        load_before=1.0,
        load_after=2.0,
    )
    return dataclasses.replace(record, **values)


def test_cell_states_the_median_with_the_smallest_and_largest_value() -> None:
    assert cell([3.0, 1.0, 2.5], 2) == "2.50 [1.00–3.00]"
    assert cell([300.4, 100.6, 200.2], 0) == "200 [101–300]"


def test_cell_counts_each_missing_value_and_names_a_reason_alone() -> None:
    assert cell([2.0, Missing.REFUSED, 4.0], 2) == "3.00 [2.00–4.00]; refused 1/3"
    assert cell([Missing.NOT_AVAILABLE] * 3, 2) == "not available"
    assert cell([Missing.NO_ANSWER, Missing.REFUSED, Missing.REFUSED], 2) == (
        "no answer 1/3; refused 2/3"
    )


def test_the_table_has_one_row_for_each_project_and_mode_of_a_commit() -> None:
    sessions = [session(mode, n) for n in (1, 2, 3) for mode in ("cold", "warm")]
    lines = table("2026-12-24", "97aa405b7", sessions).splitlines()
    assert lines[:2] == [HEADER, RULE]
    assert RULE.count("---") == HEADER.count(" | ") + 1
    assert lines[2] == (
        "| 2026-12-24 | 97aa405b7 | httpx | cold | 2.00 [2.00–2.00] | 0.40 [0.40–0.40] "
        "| 3.00 [2.00–4.00] | 4.00 [3.00–5.00] | 0.10 [0.10–0.10] | 0.50 [0.50–0.50] "
        "| not run | 100 [100–100] | 10 [10–10] |"
    )
    assert [line.split(" | ")[3] for line in lines[2:]] == ["cold", "warm"]


def test_a_server_without_stage_times_and_a_refusal_are_named_in_the_row() -> None:
    old = [session("cold", n, scan=None, stages={}) for n in (1, 2, 3)]
    assert table("d", "c", old).splitlines()[2].split(" | ")[8:11] == ["not available"] * 3
    refused = session("cold", 1, scan=None, stages={}, caller=None, refused="caller")
    cells = table("d", "c", [refused]).splitlines()[2].split(" | ")
    assert cells[6:11] == ["2.00 [2.00–2.00]", "refused", "refused", "refused", "refused"]


def test_build_processes_are_found_by_their_program_name() -> None:
    rows = [
        Process(1, 0, 0, "/Users/a/.rustup/toolchains/x/bin/cargo build --release"),
        Process(2, 0, 0, "rustc --crate-name core"),
        Process(3, 0, 0, "gradle assemble"),
        Process(4, 0, 0, "python -m tools.cargo_report"),
        Process(5, 0, 0, "vim cargo"),
    ]
    assert builds(rows) == [rows[0].command, rows[1].command, rows[2].command]


def test_the_bench_refuses_to_start_while_a_build_runs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(run, "processes", lambda: [Process(9, 1, 0, "cargo build")])
    assert run.main(["--commit", "HEAD", "--cache", str(tmp_path)]) == 2
    assert "refused: a build runs: cargo build" in capsys.readouterr().err
    assert not (tmp_path / "venvs").exists()


def test_the_bench_refuses_to_start_while_another_bench_runs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(run, "processes", lambda: [])
    with (tmp_path / "bench.lock").open("w") as held:
        fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
        assert run.main(["--commit", "HEAD", "--cache", str(tmp_path)]) == 2
    assert "refused: another bench runs" in capsys.readouterr().err


def replies(
    *sequence: Reply,
) -> tuple[Callable[[str, dict[str, str]], Callable[[float], Awaitable[Reply]]], list[str]]:
    """A fake `code_search` that answers from `sequence` and records each question."""
    asked: list[str] = []
    pending = list(sequence)

    def tool(operation: str, arguments: dict[str, str]) -> Callable[[float], Awaitable[Reply]]:
        async def ask(timeout: float) -> Reply:
            asked.append(arguments.get("scope", "definition"))
            return pending.pop(0)

        return ask

    return tool, asked


def test_snapshot_pending_is_asked_again_and_the_answer_counts() -> None:
    tool, asked = replies(
        Reply("Snapshot pending: scan runs", None), Reply(None, {"items": [1, 2]}), Reply(None, [1])
    )
    record = Session("httpx", "cold", 1)
    assert asyncio.run(answers(tool, lambda: 1.5, "name", record)) is True
    assert asked == ["definition", "definition", "calls"]
    assert (record.definition, record.definition_hits, record.caller_hits) == (1.5, 2, 1)


def test_a_refusal_ends_the_session_at_once() -> None:
    tool, asked = replies(Reply("config: no contract found", None))
    record = Session("httpx", "cold", 1)
    assert asyncio.run(answers(tool, lambda: 0.5, "name", record)) is False
    assert asked == ["definition"]
    assert (record.refused, record.refusal) == ("definition", "config: no contract found")
    assert (record.definition, record.caller) == (None, None)


def test_a_refusal_of_the_caller_question_keeps_the_definition_time() -> None:
    tool, asked = replies(Reply(None, {"items": [1]}), Reply("index failed", None))
    record = Session("httpx", "warm", 2)
    assert asyncio.run(answers(tool, lambda: 0.7, "name", record)) is False
    assert asked == ["definition", "calls"]
    assert (record.definition, record.refused) == (0.7, "caller")


def test_no_answer_within_the_limit_is_not_a_refusal() -> None:
    async def never(timeout: float) -> Reply:
        raise TimeoutError

    assert asyncio.run(first_answer(never, lambda: 0.0)) is None


def timings(running: object, last: object) -> Reply:
    return Reply(None, {"scan_timings": {"running": running, "last": last}})


def test_stage_times_are_read_when_the_scan_has_finished() -> None:
    last = {
        "outcome": "finished",
        "startup_check_seconds": 0.4,
        "base_scan_seconds": 18.7,
        "code_scan_seconds": None,
    }
    pending = [timings({"outcome": "running"}, None), timings(None, last)]

    async def info(timeout: float) -> Reply:
        return pending.pop(0)

    record = Session("archkeel", "cold", 1)
    asyncio.run(read_stages(info, lambda: 1.0, record))
    assert not pending
    assert record.scan is Scan.FINISHED
    assert record.stages == {"startup_check": 0.4, "base_scan": 18.7, "code_scan": None}


def test_a_server_without_stage_times_leaves_them_not_available() -> None:
    async def info(timeout: float) -> Reply:
        return Reply(None, {"scan_state": "ready"})

    record = Session("fd", "warm", 1)
    asyncio.run(read_stages(info, lambda: 1.0, record))
    assert (record.scan, record.stages) == (None, {})


def test_a_scan_that_runs_past_the_limit_has_no_stage_times() -> None:
    async def info(timeout: float) -> Reply:
        return timings({"outcome": "running"}, None)

    record = Session("fd", "cold", 1)
    asyncio.run(read_stages(info, lambda: 400.0, record))
    assert record.scan is Scan.RUNNING
    cells = table("d", "c", [session("cold", 1, scan=Scan.RUNNING)]).splitlines()[2]
    assert cells.split(" | ")[8:11] == ["no answer"] * 3


def test_a_build_during_a_session_stops_the_bench_after_its_raw_record(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def measured(server: Path, root: Path, state: Path, name: str, record: Session) -> Session:
        return dataclasses.replace(record, scan=Scan.FINISHED, builds=["cargo build"])

    monkeypatch.setattr(run, "processes", lambda: [])
    monkeypatch.setattr(run, "run_session", measured)
    results = tmp_path / "results.jsonl"
    roots = {p.name: tmp_path for p in run.PROJECTS}
    with pytest.raises(run.Refusal, match="a build ran during archkeel cold 1: cargo build"):
        run.measure(tmp_path, tmp_path / "server", roots, results)
    [line] = results.read_text().splitlines()
    assert json.loads(line)["scan"] == "finished"
