# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`make bench`: the history rows, their statistics, the two reads of the stage times, and the
refusals. No build and no server."""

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
from tools.bench.history import HEADER, RULE, Missing, cell, summary, table
from tools.bench.session import (
    STAGES,
    Process,
    Reading,
    Reply,
    Scan,
    Session,
    builds,
    explore,
    first_answer,
    number,
    read_scan,
)

MB = 2**20
START_LAST: dict[str, object] = {
    "outcome": "finished",
    "error": None,
    "startup_check_seconds": 0.1,
    "base_scan_seconds": 0.5,
    "code_scan_seconds": None,
}
CODE_LAST: dict[str, object] = {
    "outcome": "finished",
    "error": None,
    "startup_check_seconds": 0.2,
    "base_scan_seconds": 0.7,
    "code_scan_seconds": 1.3,
}


def reading(last: dict[str, object]) -> Reading:
    stages = {name: number(last[f"{name}_seconds"]) for name in STAGES}
    return Reading(Scan.FINISHED, stages, last)


def session(mode: str, run_: int, **values: Any) -> Session:
    record = Session(
        "httpx",
        mode,
        run_,
        initialize=0.4,
        definition=1.0 + run_,
        caller=2.0 + run_,
        start=reading(START_LAST),
        code=reading(CODE_LAST),
        peak_rss_bytes=100 * MB,
        index_bytes=10 * MB,
        load_before=1.0,
        load_after=2.0,
    )
    return dataclasses.replace(record, **values)


def cells(sessions: list[Session]) -> list[str]:
    return table("d", "c", sessions).splitlines()[4].split(" | ")


def test_cell_states_the_median_with_the_smallest_and_largest_value() -> None:
    assert cell([3.0, 1.0, 2.5], 2) == "2.50 [1.00–3.00]"
    assert cell([300.4, 100.6, 200.2], 0) == "200 [101–300]"


def test_cell_counts_each_missing_value_and_names_a_reason_alone() -> None:
    assert cell([2.0, Missing.REFUSED, 4.0], 2) == "3.00 [2.00–4.00]; refused 1/3"
    assert cell([Missing.NOT_AVAILABLE] * 3, 2) == "not available"
    assert cell([Missing.NO_ANSWER, Missing.REFUSED, Missing.REFUSED], 2) == (
        "no answer 1/3; refused 2/3"
    )


def test_a_comment_has_a_summary_line_and_one_row_for_each_project_and_mode() -> None:
    sessions = [session(mode, n) for n in (1, 2, 3) for mode in ("cold", "warm")]
    sessions += [session("cold", n, project="archkeel", definition=20.0 + n) for n in (1, 2, 3)]
    lines = table("2026-12-24", "97aa405b7", sessions).splitlines()
    assert lines[0] == (
        "**2026-12-24 · 97aa405b7 · load 2.00–2.00 · "
        "ArchKeel cold first definition 22.00 [21.00–23.00] s**"
    )
    assert lines[1:4] == ["", HEADER, RULE]
    assert RULE.count("---") == HEADER.count(" | ") + 1
    assert lines[4] == (
        "| 2026-12-24 | 97aa405b7 | httpx | cold | 2.00 [2.00–2.00] | 0.40 [0.40–0.40] "
        "| 3.00 [2.00–4.00] | 4.00 [3.00–5.00] | 0.10 [0.10–0.10] | 0.50 [0.50–0.50] "
        "| 0.20 [0.20–0.20] | 0.70 [0.70–0.70] | 1.30 [1.30–1.30] | 100 [100–100] | 10 [10–10] |"
    )
    assert [line.split(" | ")[2:4] for line in lines[4:]] == [
        ["httpx", "cold"],
        ["httpx", "warm"],
        ["archkeel", "cold"],
    ]


def test_the_summary_line_names_a_missing_archkeel_measurement() -> None:
    assert summary("d", "c", [session("cold", 1)]).endswith("first definition not measured s**")


def test_the_stage_columns_name_each_reason_without_a_time() -> None:
    old = [session("cold", n, start=None, code=None) for n in (1, 2, 3)]
    assert cells(old)[8:13] == ["not available"] * 5
    warm = session("warm", 1, code=Reading(Scan.UNCHANGED, {}, START_LAST))
    assert cells([warm])[8:13] == ["0.10 [0.10–0.10]", "0.50 [0.50–0.50]", *["not run"] * 3]
    refused = session(
        "cold", 1, start=None, code=None, definition=None, caller=None, refused="definition"
    )
    assert cells([refused])[6:13] == [*["refused"] * 2, *["not available"] * 2, *["refused"] * 3]
    broken = session("cold", 1, code=Reading(Scan.UNREADABLE, {}, {}))
    assert cells([broken])[10:13] == ["timings unreadable"] * 3


def info_replies(*lasts: object) -> Callable[[float], Awaitable[Reply]]:
    pending = list(lasts)

    async def info(timeout: float) -> Reply:
        last = pending.pop(0)
        running = {"outcome": "running"} if last is None else None
        return Reply(None, {"scan_timings": {"running": running, "last": last}})

    return info


def test_a_read_waits_until_no_scan_runs() -> None:
    result = asyncio.run(read_scan(info_replies(None, CODE_LAST), lambda: 1.0))
    assert result == Reading(
        Scan.FINISHED, {"startup_check": 0.2, "base_scan": 0.7, "code_scan": 1.3}, CODE_LAST
    )


def test_a_read_of_an_unreadable_timing_line_is_not_a_time() -> None:
    last = {**CODE_LAST, "error": "line 3 unreadable", "code_scan_seconds": None}
    result = asyncio.run(read_scan(info_replies(last), lambda: 1.0))
    assert result is not None and result.scan is Scan.UNREADABLE


def test_a_server_without_stage_times_gives_no_read() -> None:
    async def info(timeout: float) -> Reply:
        return Reply(None, {"scan_state": "ready"})

    assert asyncio.run(read_scan(info, lambda: 1.0)) is None


def test_a_scan_that_runs_past_the_limit_has_no_stage_times() -> None:
    result = asyncio.run(read_scan(info_replies(None), lambda: 400.0))
    assert result == Reading(Scan.RUNNING, {}, {})


Tool = Callable[[str, dict[str, str]], Callable[[float], Awaitable[Reply]]]


def server(*sequence: Reply) -> tuple[Tool, list[str]]:
    """A fake server that answers from `sequence` and records each question in order."""
    asked: list[str] = []
    pending = list(sequence)

    def tool(operation: str, arguments: dict[str, str]) -> Callable[[float], Awaitable[Reply]]:
        async def ask(timeout: float) -> Reply:
            asked.append(arguments.get("scope", "definition") if arguments else operation)
            return pending.pop(0)

        return ask

    return tool, asked


def timings(last: object) -> Reply:
    return Reply(None, {"scan_timings": {"running": None, "last": last}})


def test_the_start_up_scan_is_read_before_the_query_and_the_code_scan_after_it() -> None:
    tool, asked = server(
        timings(START_LAST),
        Reply("Snapshot pending: scan runs", None),
        Reply(None, {"items": [1, 2]}),
        timings(CODE_LAST),
        Reply(None, [1]),
    )
    record = Session("archkeel", "cold", 1)
    asyncio.run(explore(tool, lambda: 1.5, "name", record))
    assert asked == ["session_info", "definition", "definition", "session_info", "calls"]
    assert (record.definition, record.definition_hits, record.caller_hits) == (1.5, 2, 1)
    assert record.start == reading(START_LAST)
    assert record.code == reading(CODE_LAST)


def test_a_code_query_that_starts_no_scan_has_no_code_query_times() -> None:
    tool, _ = server(timings(START_LAST), Reply(None, [1]), timings(START_LAST), Reply(None, [1]))
    record = Session("fd", "warm", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert record.code == Reading(Scan.UNCHANGED, {}, START_LAST)


def test_a_refusal_ends_the_session_at_once() -> None:
    tool, asked = server(timings(START_LAST), Reply("config: no contract found", None))
    record = Session("httpx", "cold", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert asked == ["session_info", "definition"]
    assert (record.refused, record.refusal) == ("definition", "config: no contract found")
    assert (record.definition, record.code, record.caller) == (None, None, None)


def test_a_refusal_of_the_caller_question_keeps_the_earlier_values() -> None:
    tool, asked = server(
        timings(START_LAST),
        Reply(None, {"items": [1]}),
        timings(CODE_LAST),
        Reply("index failed", None),
    )
    record = Session("httpx", "warm", 2)
    asyncio.run(explore(tool, lambda: 0.7, "name", record))
    assert asked == ["session_info", "definition", "session_info", "calls"]
    assert (record.definition, record.code, record.refused) == (0.7, reading(CODE_LAST), "caller")


def test_no_answer_within_the_limit_is_not_a_refusal() -> None:
    async def never(timeout: float) -> Reply:
        raise TimeoutError

    assert asyncio.run(first_answer(never, lambda: 0.0)) is None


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


def test_a_build_during_a_session_stops_the_bench_after_its_raw_record(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def measured(server: Path, root: Path, state: Path, name: str, record: Session) -> Session:
        return dataclasses.replace(record, code=reading(CODE_LAST), builds=["cargo build"])

    monkeypatch.setattr(run, "processes", lambda: [])
    monkeypatch.setattr(run, "run_session", measured)
    results = tmp_path / "results.jsonl"
    roots = {p.name: tmp_path for p in run.PROJECTS}
    with pytest.raises(run.Refusal, match="a build ran during archkeel cold 1: cargo build"):
        run.measure(tmp_path, tmp_path / "server", roots, results)
    [line] = results.read_text().splitlines()
    assert json.loads(line)["code"]["scan"] == "finished"
