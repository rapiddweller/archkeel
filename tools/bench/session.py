# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One measured MCP session of `make bench`: start `archkeel mcp` over stdio and time its answers.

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
# The code index build of a connection (AD-4463); an older server has no such key.
CODE_INDEX = "code_index"
BUILDING = "building"
# The start-up scan in `scan_timings`; a code query never replaces it (#3043).
START = "start"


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


def foreign_builds(rows: Sequence[Process], root: int) -> list[str]:
    """The build processes outside the process tree of `root`.

    The core of the session runs `cargo metadata` and `rustc --print sysroot` for Rust evidence;
    those are not a foreign build (#3046).
    """
    own = {p.pid for p in descendants(rows, root)}
    return builds([p for p in rows if p.pid not in own])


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
            self.builds.update(command[:120] for command in foreign_builds(rows, os.getpid()))
            self._done.wait(SAMPLE_SECONDS)

    def finish(self) -> None:
        self._done.set()
        self.join()


class Stage(StrEnum):
    """A stage of a scan; `scan_timings` names its time `<stage>_seconds` (#3039)."""

    STARTUP_CHECK = "startup_check"
    BASE_SCAN = "base_scan"
    CODE_SCAN = "code_scan"


class Layer(StrEnum):
    """The `layer` of a `scan_timings` sample, as #3039 decided; another value is an error."""

    IDENTITY = "identity"
    BASE_VERIFICATION = "base_verification"
    BASE_DISCOVERY = "base_discovery"
    CODE = "code"


BASE_LAYERS = frozenset({Layer.BASE_VERIFICATION, Layer.BASE_DISCOVERY})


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
    stages: dict[Stage, float | None]
    last: dict[str, object]
    # The Base layer of the scan: a start-up scan can run Verification or Discovery.
    base_layers: tuple[Layer, ...] = ()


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
    # `index_state` of the first definition answer; None: a server before AD-4463.
    definition_state: str | None = None
    caller: float | None = None
    caller_hits: int | None = None
    refused: str | None = None
    refusal: str | None = None
    timings: bool = False
    has_start: bool = False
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
    ask: Callable[[float], Awaitable[Reply]], since: Callable[[], float]
) -> Reply | None:
    """Ask until the first answer; None after 300 s. A refusal raises `Refused` at once."""
    while since() < LIMIT:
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


def names(name: str, content: object) -> bool:
    """The answer has a definition of `name`: the measured time is the time to this answer.

    An item name is qualified, such as `archkeel.exchange.core_binary.locate_core`; each language
    of the bench projects uses "." as the separator. Its last segment must equal `name`.
    """
    items = content.get("items") if isinstance(content, Mapping) else None
    return isinstance(items, list) and any(
        isinstance(item, Mapping)
        and isinstance(item.get("name"), str)
        and item["name"].rpartition(".")[2] == name
        for item in items
    )


def index_state(content: object) -> str | None:
    state = content.get("index_state") if isinstance(content, Mapping) else None
    return state if isinstance(state, str) else None


def reading(scan: Mapping[str, object], outcome: Scan | None = None) -> Reading:
    if outcome is None:
        outcome = Scan.UNREADABLE if scan["error"] is not None else Scan(str(scan["outcome"]))
    stages = {stage: number(scan[f"{stage}_seconds"]) for stage in Stage}
    return Reading(outcome, stages, dict(scan), base_layers(scan))


def base_layers(scan: Mapping[str, object]) -> tuple[Layer, ...]:
    samples = scan["samples"]
    if not isinstance(samples, list):
        raise ValueError(f"scan_timings samples are not a list: {samples!r}")
    layers = {Layer(str(sample["layer"])) for sample in samples}
    return tuple(sorted(layers & BASE_LAYERS))


def building(content: Mapping[str, object]) -> bool:
    """A background code index build runs or waits for its store selection."""
    index = content.get(CODE_INDEX)
    return isinstance(index, Mapping) and index.get("state") == BUILDING


def scan_of(timings: Mapping[str, object], key: str) -> Mapping[str, object] | None:
    scan = timings[key]
    if scan is not None and not isinstance(scan, Mapping):
        raise ValueError(f"session_info.{TIMINGS}.{key} is not an object: {scan!r}")
    return scan


async def read_scans(
    info: Callable[[float], Awaitable[Reply]], since: Callable[[], float], record: Session
) -> None:
    """Ask `session_info` until no scan runs and no code index builds, then keep `start` and
    `last` of `scan_timings`.

    `start` is the start-up scan (#3043). `last` is the scan of the first code query; it equals
    `start` when that query started no scan. A server without `start` gives no start-up read.
    """
    while True:
        reply = await info(LIMIT)
        if reply.error is not None:
            raise RuntimeError(f"session_info failed: {reply.error[:300]}")
        if not isinstance(reply.content, Mapping) or TIMINGS not in reply.content:
            return
        timings = reply.content[TIMINGS]
        if not isinstance(timings, Mapping):
            raise ValueError(f"session_info.{TIMINGS} is not an object: {timings!r}")
        record.timings = True
        running = scan_of(timings, "running")
        if (running is None and not building(reply.content)) or since() >= LIMIT:
            break
        await asyncio.sleep(POLL_SECONDS)
    record.has_start = START in timings
    start = scan_of(timings, START) if record.has_start else None
    last = scan_of(timings, "last")
    record.start = None if start is None else reading(start)
    if running is not None:
        record.code = reading(running, Scan.RUNNING)
    elif last is not None and last != start:
        record.code = reading(last)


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
    """Ask the definition right after initialize, then the caller, then read the scans.

    The times are end to end: the definition question goes out at once and is asked again while
    the snapshot is pending, as in the earlier runs. The stage times are read once at the end.
    A refusal or a step without an answer ends the session.
    """

    try:
        definition = await first_answer(tool("code_search", {"text": name}), since)
        if definition is None:
            return
        record.definition = since()
        if not names(name, definition.content):
            raise ValueError(f"the first definition answer does not name {name}")
        record.definition_hits = hits(name, definition.content)
        record.definition_state = index_state(definition.content)
        caller = await first_answer(tool("code_search", {"text": name, "scope": "calls"}), since)
        if caller is None:
            return
        record.caller, record.caller_hits = since(), hits(name, caller.content)
    except Refused as refusal:
        record.refused = "caller" if record.definition is not None else "definition"
        record.refusal = str(refusal)
        return
    await read_scans(tool("session_info", {}), since, record)


async def measure(server: Path, root: Path, state: Path, name: str, record: Session) -> None:
    # Only a measured session needs the client: the tests of this module import it without one.
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client
    from mcp.types import CallToolResult, TextContent

    if record.mode == "cold":
        shutil.rmtree(state, ignore_errors=True)
    environment = {**os.environ, "XDG_CACHE_HOME": str(state)}
    parameters = StdioServerParameters(
        command=str(server), args=["mcp", "--root", str(root)], env=environment, cwd=str(root)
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
