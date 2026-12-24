# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The scan request of `archkeel-core`: the core selects and runs the collector (AD-406, AD-881).

The shell sends the scan identity only: the repository root, the configuration file, and the Git
head and dirty state that the shell read. It sends no facts. The core reads the configuration and
the contract, checks the Git claim against the repository, derives the collection request and runs
the collector. `read_frame` then binds the frame to the same identity (AD-432).

A dead core (an abort, a stack overflow, an allocation failure) has an exit code that
`read_frame` refuses, so the run has no verdict (exit 2), never a PASS. The shell stops the core
after `_TIMEOUT_SECONDS`.
"""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import threading
from collections.abc import Iterator
from contextlib import AbstractContextManager, contextmanager
from contextvars import ContextVar
from pathlib import Path
from time import monotonic
from typing import BinaryIO, Final, Protocol, TextIO

from .core_frame import read_refusal
from .core_json import CoreError, CoreExit, CoreRefused
from .timings import is_store_timing

SCAN_PROTOCOL: Final = "archkeel-core-scan-2"
# The core writes `HEARTBEAT` on standard error when the run made progress (AD-2380). The shell
# stops it after `_TIMEOUT_SECONDS` of silence, so a long cold compiler-facts build is no timeout
# and a hung collector is. The ceiling bounds a core that moves and never answers.
_HEARTBEAT: Final = b"archkeel-core-heartbeat\n"
# The largest measured frame of this repository is 73 MB (the Explorer scan of ArchKeel itself).
# The bound is seven times that: a larger frame would not fit the shell heap in any case.
SCAN_RESPONSE_BYTES: Final = 512 << 20
_CHUNK_BYTES: Final = 1 << 20
_TIMEOUT_SECONDS: Final = 600
_CEILING_SECONDS: Final = 2 * 3600
_CANCEL: ContextVar[threading.Event | None] = ContextVar("scan_cancel", default=None)


class TimingObserver(Protocol):
    """A receiver of the store timing lines of the Core calls in one context."""

    def receive(self, line: bytes) -> None:
        """Take one store timing line while the core runs."""

    def fail(self, error: Exception) -> None:
        """Keep the error of `receive`. The core call goes on."""


_TIMINGS_OBSERVER: ContextVar[TimingObserver | None] = ContextVar(
    "store_timings_observer", default=None
)


@contextmanager
def cancel_on_shutdown(stop: threading.Event) -> Iterator[None]:
    """Limit cancellation to Core calls in the current startup worker."""
    token = _CANCEL.set(stop)
    try:
        yield
    finally:
        _CANCEL.reset(token)


@contextmanager
def observe_store_timings(observer: TimingObserver) -> Iterator[None]:
    """Give each store timing line of the Core calls in this context to `observer` while the core
    runs. The reader gives an error of `observer.receive` to `observer.fail` and reads on."""
    token = _TIMINGS_OBSERVER.set(observer)
    try:
        yield
    finally:
        _TIMINGS_OBSERVER.reset(token)


def _child_environment(compiler_facts: bool | None) -> dict[str, str] | None:
    if compiler_facts is None:
        return None
    env = os.environ.copy()
    if compiler_facts and env.get("ARCHKEEL_ALLOW_BUILD", "1") != "1":
        raise CoreError("The operator has disabled compiler facts.")
    env["ARCHKEEL_ALLOW_BUILD"] = "1" if compiler_facts else "0"
    return env


def exchange(
    binary: str,
    kind: str,
    request: bytes,
    stderr_sink: list[bytes] | None = None,
    *,
    arguments: tuple[str, ...] = (),
    output: BinaryIO | None = None,
    max_output_bytes: int | None = None,
    compiler_facts: bool | None = None,
) -> tuple[bytes, int]:
    """Run the core with one encoded request and a time limit, and give its standard output and exit
    code. Exit 2 (no frame) is a `CoreError`. A caller that wants the standard error of a run that
    gave a frame (the timings of #659) passes a list; the bytes are appended to it.
    A stream destination keeps large worker output outside the shell heap. Progress is not shown
    here: the caller wraps the call in `scan_progress`, so the line names the scanned root.
    CLI calls inherit operator policy. Explorer requests either an explicit compiler run or a
    source-only child. Only the child receives the selected policy."""
    if max_output_bytes is not None and (max_output_bytes < 1 or output is not None):
        raise ValueError("the output byte limit requires a positive size and a captured response")
    stop, observe = _CANCEL.get(), _TIMINGS_OBSERVER.get()
    if stop is not None and stop.is_set():
        raise CoreError("the scan was cancelled")
    try:
        process = subprocess.Popen(
            [binary, kind, *arguments],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE if output is None else output,
            stderr=subprocess.PIPE,
            start_new_session=sys.platform != "win32",
            env=_child_environment(compiler_facts),
        )
    except OSError as error:
        raise CoreError(f"the core could not execute: {error}") from error
    last_beat = [monotonic()]
    pieces: dict[str, bytes] = {}
    errors: list[bytes] = []
    oversized = threading.Event()

    def read_stderr() -> None:
        assert process.stderr is not None
        with process.stderr as stream:
            for line in stream:
                last_beat[0] = monotonic()
                # A store timing line is a diagnostic, not error text: a refusal must stay alone.
                if is_store_timing(line):
                    if observe is not None:
                        try:
                            observe.receive(line)
                        except Exception as error:  # noqa: BLE001 - a diagnostic never stops the core
                            observe.fail(error)
                elif line != _HEARTBEAT:
                    errors.append(line)

    def read_stdout() -> None:
        assert process.stdout is not None
        with process.stdout as stream:
            if max_output_bytes is None:
                pieces["out"] = stream.read()
            else:
                chunks: list[bytes] = []
                size = 0
                while chunk := os.read(stream.fileno(), _CHUNK_BYTES):
                    chunks.append(chunk)
                    size += len(chunk)
                    if size > max_output_bytes:
                        oversized.set()
                        break
                pieces["out"] = b"".join(chunks)

    def write_stdin() -> None:
        assert process.stdin is not None
        try:
            with process.stdin as stream:
                stream.write(request)
        except OSError:  # the core exited before it read the request: its exit code speaks
            pass

    threads = [threading.Thread(target=run, daemon=True) for run in (read_stderr, write_stdin)]
    if output is None:
        threads.append(threading.Thread(target=read_stdout, daemon=True))
    for thread in threads:
        thread.start()
    started = monotonic()
    while process.poll() is None:
        now = monotonic()
        silent = now - last_beat[0] > _TIMEOUT_SECONDS
        cancelled = stop is not None and stop.is_set()
        if cancelled or silent or now - started > _CEILING_SECONDS or oversized.is_set():
            if sys.platform == "win32":
                try:
                    subprocess.run(
                        ["taskkill", "/PID", str(process.pid), "/T", "/F"],
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                        check=False,
                        timeout=10,
                    )
                except (OSError, subprocess.TimeoutExpired):
                    pass
                if process.poll() is None:
                    process.kill()
            else:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            process.wait()
            for thread in threads:
                thread.join()
            if cancelled:
                raise CoreError("the scan was cancelled")
            if oversized.is_set():
                raise CoreError("the core response exceeds the output byte limit")
            what = f"{_TIMEOUT_SECONDS} s of silence" if silent else f"{_CEILING_SECONDS} s"
            raise CoreError(f"the core did not answer in {what}")
        try:
            process.wait(timeout=min(0.05, _TIMEOUT_SECONDS / 4))
        except subprocess.TimeoutExpired:
            continue
    for thread in threads:
        thread.join()
    if oversized.is_set():
        raise CoreError("the core response exceeds the output byte limit")

    stdout, stderr, code = pieces.get("out", b""), b"".join(errors), process.returncode
    if stderr_sink is not None:
        stderr_sink.append(stderr)
    if code == CoreExit.REFUSED:
        if stdout or (output is not None and output.tell()):
            raise CoreError("the core wrote frame bytes with exit 2")
        gap = read_refusal(stderr)
        if gap is not None:
            raise CoreRefused(f"{gap.subject}: {gap.reason}", gap=gap)
        message = stderr.decode("utf-8", errors="replace").strip()[-2000:]
        raise CoreError(f"the core refused the request (exit 2): {message}")
    return stdout or b"", code


_PROGRESS_DELAY: Final = 3.0


@contextmanager
def _progress(
    where: str, stream: TextIO | None = None, delay: float = _PROGRESS_DELAY
) -> Iterator[None]:
    """A progress line on standard error for a scan that runs past `delay` seconds (#1621).

    The core answers with one frame, so the shell knows the time and not the steps. On a terminal
    the line is rewritten each second and removed at the end; on a pipe it is written once.
    Standard output is never touched.
    """
    out = stream if stream is not None else sys.stderr
    stop = threading.Event()
    started = monotonic()
    tty = out.isatty()
    shown = False

    def tick() -> None:
        nonlocal shown
        if stop.wait(delay):
            return
        while True:
            text = f"archkeel: scanning {where}, {int(monotonic() - started)} s so far..."
            out.write(f"\r{text}" if tty else f"{text}\n")
            out.flush()
            shown = True
            if not tty or stop.wait(1.0):
                return

    worker = threading.Thread(target=tick, daemon=True)
    worker.start()
    try:
        yield
    finally:
        stop.set()
        worker.join()
        if shown and tty:
            out.write("\r\033[K")
            out.flush()


def scan_progress(root: Path) -> AbstractContextManager[None]:
    """The progress line of a scan of `root`, named by the root and not by the working folder."""
    return _progress(root.name or str(root))
