# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One measured MCP session of `make bench`: start `archkeel-mcp` over stdio and time its answers.

Times are seconds since the server process started. A step without an answer after 300 s has no
value. `Snapshot pending` means "not ready yet": the client asks again after 0.2 s. Any other error
of the tool is a refusal and ends the session at once.
"""

from __future__ import annotations

import asyncio
import json
import os
import shutil
import signal
import subprocess
import threading
import time
from collections.abc import Awaitable, Callable, Mapping, Sequence
from dataclasses import dataclass, field
from enum import StrEnum
from pathlib import Path

LIMIT = 300.0
PENDING = "Snapshot pending"
RETRY_SECONDS = 0.2
SAMPLE_SECONDS = 0.1
BUILD_TOOLS = frozenset({"cargo", "rustc", "gradle"})
POLL_SECONDS = 0.5
# The key of `session_info` that issue #3039 adds; a server without it has no stage times.
TIMINGS = "scan_timings"
STAGES = ("startup_check", "base_scan", "code_scan")


@dataclass(frozen=True)
class Process:
    pid: int
    ppid: int
    rss_bytes: int
    command: str


def processes() -> list[Process]:
    out = subprocess.run(
        ["ps", "axo", "pid=,ppid=,rss=,command="], capture_output=True, text=True, check=True
    ).stdout
    rows = (line.split(None, 3) for line in out.splitlines())
    return [Process(int(r[0]), int(r[1]), int(r[2]) * 1024, r[3]) for r in rows if len(r) == 4]


def builds(rows: Sequence[Process]) -> list[str]:
    """The commands of the running build processes (cargo, rustc, gradle)."""
    return [p.command for p in rows if Path(p.command.split(" ", 1)[0]).name in BUILD_TOOLS]


def descendants(rows: Sequence[Process], root: int) -> list[Process]:
    children: dict[int, list[Process]] = {}
    for p in rows:
        children.setdefault(p.ppid, []).append(p)
    found, todo = [], [root]
    while todo:
        for child in children.get(todo.pop(), []):
            found.append(child)
            todo.append(child.pid)
    return found


class Sampler(threading.Thread):
    """Peak resident memory of the process tree of this client, and any build process seen."""

    def __init__(self) -> None:
        super().__init__(daemon=True)
        self.peak_rss_bytes = 0
        self.seen: dict[int, str] = {}
        self.builds: set[str] = set()
        self._done = threading.Event()

    def run(self) -> None:
        while not self._done.is_set():
            rows = processes()
            tree = [p for p in descendants(rows, os.getpid()) if not p.command.startswith("ps ")]
            self.seen.update((p.pid, p.command) for p in tree)
            self.peak_rss_bytes = max(self.peak_rss_bytes, sum(p.rss_bytes for p in tree))
            self.builds.update(command[:120] for command in builds(rows))
            self._done.wait(SAMPLE_SECONDS)

    def finish(self) -> None:
        self._done.set()
        self.join()


class Scan(StrEnum):
    """The outcome of the last scan in `scan_timings`.

    RUNNING: not finished within the limit. UNREADABLE: `last.error` names an unreadable timing
    line.
    """

    FINISHED = "finished"
    FAILED = "failed"
    RUNNING = "running"
    UNREADABLE = "unreadable"


@dataclass(frozen=True)
class Reading:
    """One scan of `scan_timings`: its outcome, its three stage times and the raw record."""

    scan: Scan
    stages: dict[str, float | None]
    last: dict[str, object]


@dataclass(frozen=True)
class Reply:
    """One tool answer: an error text or the decoded content."""

    error: str | None
    content: object


@dataclass
class Session:
    project: str
    mode: str
    run: int
    initialize: float | None = None
    definition: float | None = None
    definition_hits: int | None = None
    caller: float | None = None
    caller_hits: int | None = None
    refused: str | None = None
    refusal: str | None = None
    # `last` holds one scan only: the code-query scan replaces the start-up scan (#3039).
    timings: bool = False
    start: Reading | None = None
    code: Reading | None = None
    peak_rss_bytes: int = 0
    index_bytes: int = 0
    load_before: float = 0.0
    load_after: float = 0.0
    builds: list[str] = field(default_factory=list)

    @property
    def load(self) -> float:
        return max(self.load_before, self.load_after)


class Refused(Exception):
    """The tool answered with an error other than `Snapshot pending`."""


async def first_answer(
    ask: Callable[[float], Awaitable[Reply]],
    since: Callable[[], float],
    alongside: Callable[[], None] | None = None,
) -> Reply | None:
    """Ask until the first answer; None after 300 s. A refusal raises `Refused` at once.

    `alongside` starts work beside each question; the question does not wait for it.
    """
    while since() < LIMIT:
        if alongside is not None:
            alongside()
        try:
            reply = await ask(max(1.0, LIMIT - since()))
        except TimeoutError:
            return None
        if reply.error is None:
            return reply
        if PENDING not in reply.error:
            raise Refused(reply.error[:300])
        await asyncio.sleep(RETRY_SECONDS)
    return None


def hits(name: str, content: object) -> int:
    """The number of answer items; for a text answer, the occurrences of the name."""
    if isinstance(content, Mapping):
        for key in ("items", "results", "rows", "matches", "callers", "symbols"):
            if isinstance(content.get(key), list):
                return len(content[key])
    if isinstance(content, list):
        return len(content)
    return json.dumps(content).count(name)


# The layers of `scan_timings` samples that only the scan of the first code query has (#3039).
CODE_QUERY_LAYERS = frozenset({"code", "base_discovery"})


def is_code_query(scan: Mapping[str, object]) -> bool:
    """The scan of the first code query: a Code or Discovery Base layer, or two identity checks.

    The start-up scan of the default start has one identity check and the Verification Base.
    """
    samples = scan["samples"]
    if not isinstance(samples, list):
        raise ValueError(f"scan_timings samples are not a list: {samples!r}")
    layers = [str(sample["layer"]) for sample in samples]
    return bool(CODE_QUERY_LAYERS.intersection(layers)) or layers.count("identity") >= 2


def reading(scan: Mapping[str, object], outcome: Scan | None = None) -> Reading:
    if outcome is None:
        outcome = Scan.UNREADABLE if scan["error"] is not None else Scan(str(scan["outcome"]))
    stages = {stage: number(scan[f"{stage}_seconds"]) for stage in STAGES}
    return Reading(outcome, stages, dict(scan))


class ScanReader:
    """Reads `scan_timings` of `session_info` and keeps the start-up scan and the scan of the
    first code query apart. It measures nothing itself."""

    def __init__(self, info: Callable[[float], Awaitable[Reply]], record: Session) -> None:
        self._info = info
        self._record = record
        self._peek: asyncio.Task[None] | None = None

    async def _timings(self) -> Mapping[str, object] | None:
        reply = await self._info(LIMIT)
        if reply.error is not None:
            raise RuntimeError(f"session_info failed: {reply.error[:300]}")
        if not isinstance(reply.content, Mapping) or TIMINGS not in reply.content:
            return None
        timings = reply.content[TIMINGS]
        if not isinstance(timings, Mapping):
            raise ValueError(f"session_info.{TIMINGS} is not an object: {timings!r}")
        self._record.timings = True
        return timings

    def _keep(self, scan: object, outcome: Scan | None = None) -> None:
        if not isinstance(scan, Mapping):
            raise ValueError(f"a scan of {TIMINGS} is not an object: {scan!r}")
        if is_code_query(scan):
            self._record.code = reading(scan, outcome)
        else:
            self._record.start = reading(scan, outcome)

    def peek(self) -> None:
        """Start one read of `last` beside a question, unless a read is still in flight.

        `last` changes only when a scan finishes. While the code-index scan of the first query
        runs, `last` still holds the start-up scan, so a read beside the question keeps it.
        """
        if self._peek is None or self._peek.done():
            self._peek = asyncio.create_task(self._read_last())

    async def _read_last(self) -> None:
        timings = await self._timings()
        if timings is not None and timings["last"] is not None:
            self._keep(timings["last"])

    async def drain(self) -> None:
        """Wait for the read in flight; call it after the answer is timed."""
        if self._peek is not None:
            await self._peek

    async def settle(self, since: Callable[[], float]) -> None:
        """Ask until no scan runs, then keep `last`; a scan past the limit is kept as RUNNING."""
        while (timings := await self._timings()) is not None:
            if timings["running"] is None:
                if timings["last"] is not None:
                    self._keep(timings["last"])
                return
            if since() >= LIMIT:
                self._keep(timings["running"], Scan.RUNNING)
                return
            await asyncio.sleep(POLL_SECONDS)


def number(value: object) -> float | None:
    if value is None:
        return None
    if isinstance(value, int | float):
        return float(value)
    raise ValueError(f"a stage time is not a number: {value!r}")


def index_bytes(path: Path) -> int:
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file() and not p.is_symlink())


def stop_leftovers(seen: Mapping[int, str]) -> None:
    """Stop the processes that this session started and that still run, each by its own PID."""
    alive = {p.pid: p.command for p in processes()}
    for pid, command in seen.items():
        if alive.get(pid) == command:
            os.kill(pid, signal.SIGTERM)


Tool = Callable[[str, dict[str, str]], Callable[[float], Awaitable[Reply]]]


async def explore(tool: Tool, since: Callable[[], float], name: str, record: Session) -> None:
    """Ask the definition right after initialize, then the caller; read the scans on the way.

    The times are end to end: the definition question goes out at once and is asked again while
    the snapshot is pending, as in the earlier runs. Beside each definition question, one read of
    `last` keeps the start-up scan, because the scan of the first code query replaces it. A later
    query does not replace `last`, so the code-query scan is read after the caller answer. A
    refusal or a step without an answer ends the session.
    """
    reader = ScanReader(tool("session_info", {}), record)

    async def answer(
        arguments: dict[str, str], alongside: Callable[[], None] | None = None
    ) -> tuple[float, int] | None:
        reply = await first_answer(tool("code_search", arguments), since, alongside)
        return None if reply is None else (since(), hits(name, reply.content))

    try:
        definition = await answer({"text": name}, reader.peek)
        await reader.drain()
        if definition is None:
            return
        record.definition, record.definition_hits = definition
        caller = await answer({"text": name, "scope": "calls"})
        if caller is None:
            return
        record.caller, record.caller_hits = caller
    except Refused as refusal:
        record.refused = "caller" if record.definition is not None else "definition"
        record.refusal = str(refusal)
        return
    await reader.settle(since)


async def measure(server: Path, root: Path, state: Path, name: str, record: Session) -> None:
    # The fast test environment has no `mcp` extra; only a measured session needs the client.
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client
    from mcp.types import CallToolResult, TextContent

    if record.mode == "cold":
        shutil.rmtree(state, ignore_errors=True)
    environment = {**os.environ, "XDG_CACHE_HOME": str(state)}
    parameters = StdioServerParameters(
        command=str(server), args=["--root", str(root)], env=environment, cwd=str(root)
    )
    started = time.monotonic()

    def since() -> float:
        return round(time.monotonic() - started, 3)

    def decode(result: object) -> Reply:
        if not isinstance(result, CallToolResult):
            return Reply(f"not a tool result: {type(result).__name__}", None)
        text = "".join(part.text for part in result.content if isinstance(part, TextContent))
        if result.is_error:
            return Reply(text, None)
        if result.structured_content is not None:
            return Reply(None, result.structured_content)
        try:
            return Reply(None, json.loads(text))
        except ValueError:
            return Reply(None, text)

    with (state.parent / f"{state.name}-{record.mode}-{record.run}.log").open("w") as log:
        async with stdio_client(parameters, errlog=log) as (read, write):
            async with ClientSession(read, write) as client:
                await asyncio.wait_for(client.initialize(), LIMIT)
                record.initialize = since()

                def tool(
                    operation: str, arguments: dict[str, str]
                ) -> Callable[[float], Awaitable[Reply]]:
                    async def ask(timeout: float) -> Reply:
                        return decode(
                            await asyncio.wait_for(client.call_tool(operation, arguments), timeout)
                        )

                    return ask

                await explore(tool, since, name, record)


def run_session(server: Path, root: Path, state: Path, name: str, record: Session) -> Session:
    """Measure one session into `record`; sample the server tree during the whole session."""
    state.parent.mkdir(parents=True, exist_ok=True)
    sampler = Sampler()
    record.load_before = os.getloadavg()[0]
    sampler.start()
    try:
        asyncio.run(asyncio.wait_for(measure(server, root, state, name, record), LIMIT + 30))
    except TimeoutError:
        pass  # The steps without a time have no answer within the limit.
    finally:
        sampler.finish()
        stop_leftovers(sampler.seen)
    record.load_after = os.getloadavg()[0]
    record.peak_rss_bytes = sampler.peak_rss_bytes
    record.builds = sorted(sampler.builds)
    record.index_bytes = index_bytes(state) if state.exists() else 0
    return record
