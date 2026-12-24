# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`make bench`: the history rows, their statistics, the reads of `scan_timings`, and the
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
    Process,
    Reading,
    Reply,
    Scan,
    ScanReader,
    Session,
    builds,
    explore,
    first_answer,
    is_code_query,
    reading,
)

MB = 2**20
START_LAST: dict[str, object] = {
    "outcome": "finished",
    "error": None,
    "startup_check_seconds": 0.1,
    "base_scan_seconds": 0.5,
    "code_scan_seconds": None,
    "samples": [{"layer": "identity"}, {"layer": "base_verification"}],
}
CODE_LAST: dict[str, object] = {
    "outcome": "finished",
    "error": None,
    "startup_check_seconds": 0.2,
    "base_scan_seconds": 0.7,
    "code_scan_seconds": 1.3,
    "samples": [{"layer": "identity"}, {"layer": "base_discovery"}, {"layer": "code"}],
}
RUNNING: dict[str, object] = {
    **START_LAST,
    "outcome": "running",
    "samples": [{"layer": "identity"}],
}


def session(mode: str, run_: int, **values: Any) -> Session:
    record = Session(
        "httpx",
        mode,
        run_,
        initialize=0.4,
        definition=1.0 + run_,
        caller=2.0 + run_,
        timings=True,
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
    old = [session("cold", n, timings=False, start=None, code=None) for n in (1, 2, 3)]
    assert cells(old)[8:13] == ["not available"] * 5
    assert cells([session("cold", 1, start=None)])[8:10] == ["not captured"] * 2
    warm = session("warm", 1, code=None)
    assert cells([warm])[8:13] == ["0.10 [0.10–0.10]", "0.50 [0.50–0.50]", *["not run"] * 3]
    refused = session(
        "cold", 1, start=None, code=None, definition=None, caller=None, refused="definition"
    )
    assert cells([refused])[6:13] == ["refused"] * 7
    broken = session("cold", 1, code=Reading(Scan.UNREADABLE, {}, {}))
    assert cells([broken])[10:13] == ["timings unreadable"] * 3
    late = session("cold", 1, code=Reading(Scan.RUNNING, {}, {}))
    assert cells([late])[10:13] == ["no answer"] * 3


def test_the_code_query_scan_is_told_apart_by_its_layers() -> None:
    assert not is_code_query(START_LAST)
    assert is_code_query(CODE_LAST)
    assert is_code_query({"samples": [{"layer": "identity"}, {"layer": "identity"}]})
    assert not is_code_query({"samples": [{"layer": "identity"}]})


Tool = Callable[[str, dict[str, str]], Callable[[float], Awaitable[Reply]]]


def server(answers: list[Reply], scans: list[tuple[object, object]]) -> tuple[Tool, list[str]]:
    """A fake server: `code_search` answers from `answers`, `session_info` shows `scans` as
    (running, last) pairs; the last pair stays. Each question is recorded in order."""
    asked: list[str] = []

    def tool(operation: str, arguments: dict[str, str]) -> Callable[[float], Awaitable[Reply]]:
        async def ask(timeout: float) -> Reply:
            if operation == "session_info":
                asked.append(operation)
                running, last = scans.pop(0) if len(scans) > 1 else scans[0]
                return Reply(None, {"scan_timings": {"running": running, "last": last}})
            asked.append(arguments.get("scope", "definition"))
            return answers.pop(0)

        return ask

    return tool, asked


PENDING = Reply("Snapshot pending: scan runs", None)


def test_the_definition_goes_out_at_once_and_a_read_beside_it_keeps_the_start_up_scan() -> None:
    tool, asked = server(
        [PENDING, PENDING, Reply(None, {"items": [1, 2]}), Reply(None, [1])],
        # The start-up scan runs, then the code-index scan runs while `last` holds the start-up.
        [(RUNNING, None), (RUNNING, None), (CODE_LAST, START_LAST), (None, CODE_LAST)],
    )
    record = Session("archkeel", "cold", 1)
    asyncio.run(explore(tool, lambda: 1.5, "name", record))
    assert asked == [
        "definition",
        "session_info",
        "definition",
        "session_info",
        "definition",
        "session_info",
        "calls",
        "session_info",
    ]
    assert (record.definition, record.definition_hits, record.caller_hits) == (1.5, 2, 1)
    assert (record.start, record.code) == (reading(START_LAST), reading(CODE_LAST))


def test_a_start_up_scan_replaced_before_any_read_is_not_captured() -> None:
    tool, asked = server([Reply(None, [1]), Reply(None, [1])], [(None, CODE_LAST)])
    record = Session("httpx", "cold", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert asked == ["definition", "session_info", "calls", "session_info"]
    assert (record.start, record.code) == (None, reading(CODE_LAST))
    assert cells([dataclasses.replace(record, initialize=0.1)])[8:10] == ["not captured"] * 2


def test_a_code_query_that_starts_no_scan_leaves_the_start_up_scan_in_last() -> None:
    tool, _ = server([Reply(None, [1]), Reply(None, [1])], [(None, START_LAST)])
    record = Session("fd", "warm", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert (record.start, record.code) == (reading(START_LAST), None)


def test_a_scan_that_runs_past_the_limit_is_kept_as_running() -> None:
    tool, _ = server([], [(CODE_LAST, None)])
    record = Session("fd", "cold", 1)
    asyncio.run(ScanReader(tool("session_info", {}), record).settle(lambda: 400.0))
    assert record.code is not None and record.code.scan is Scan.RUNNING


def test_an_unreadable_timing_line_is_not_a_time() -> None:
    broken = {**CODE_LAST, "error": "line 3 unreadable", "code_scan_seconds": None}
    assert reading(broken).scan is Scan.UNREADABLE


def test_a_server_without_stage_times_gives_no_read() -> None:
    async def info(timeout: float) -> Reply:
        return Reply(None, {"scan_state": "ready"})

    def tool(operation: str, arguments: dict[str, str]) -> Callable[[float], Awaitable[Reply]]:
        async def ask(timeout: float) -> Reply:
            return Reply(None, [1])

        return info if operation == "session_info" else ask

    record = Session("fd", "cold", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert (record.timings, record.start, record.code) == (False, None, None)


def test_a_refusal_ends_the_session_at_once() -> None:
    tool, asked = server([Reply("config: no contract found", None)], [(None, START_LAST)])
    record = Session("httpx", "cold", 1)
    asyncio.run(explore(tool, lambda: 0.5, "name", record))
    assert asked.count("definition") == 1 and "calls" not in asked
    assert (record.refused, record.refusal) == ("definition", "config: no contract found")
    assert (record.definition, record.caller) == (None, None)


def test_a_refusal_of_the_caller_question_keeps_the_earlier_values() -> None:
    tool, asked = server(
        [PENDING, Reply(None, {"items": [1]}), Reply("index failed", None)], [(None, START_LAST)]
    )
    record = Session("httpx", "warm", 2)
    asyncio.run(explore(tool, lambda: 0.7, "name", record))
    assert asked == ["definition", "session_info", "definition", "session_info", "calls"]
    assert (record.definition, record.start, record.refused) == (
        0.7,
        reading(START_LAST),
        "caller",
    )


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
