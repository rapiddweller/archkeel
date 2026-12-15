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
from collections.abc import Iterator, Sequence
from contextlib import AbstractContextManager, contextmanager
from contextvars import ContextVar
from pathlib import Path
from time import monotonic, sleep
from typing import BinaryIO, Final, TextIO

from .core_frame import read_refusal
from .core_json import CoreError, CoreExit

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
# Git calls have no heartbeat: they keep one fixed limit.
_GIT_TIMEOUT_SECONDS: Final = 1800
# The fixed executable and the environment names of `src/native/collect/src/git.rs`, never `PATH`.
_GIT: Final = "C:/Program Files/Git/cmd/git.exe" if sys.platform == "win32" else "/usr/bin/git"
_GIT_ENVIRONMENT: Final = ("HOME", "USERPROFILE", "XDG_CONFIG_HOME", "SystemRoot", "SYSTEMROOT")
_OID: Final = "# branch.oid "


def identity(root: Path, *, pathspec: Sequence[str] = ()) -> tuple[str, bool] | None:
    """The commit of `HEAD` and the dirty state as the shell reads them, or `None`.

    `None` sends no claim: the core then refuses the repository itself and names the cause, or
    `read_frame` refuses a frame that names a commit the shell did not read.
    """
    command = [
        _GIT,
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.untrackedCache=false",
        "-C",
        str(root),
        "status",
        "--porcelain=v2",
        "--branch",
        "--untracked-files=normal",
        *pathspec,
    ]
    environment = {key: os.environ[key] for key in _GIT_ENVIRONMENT if key in os.environ}
    try:
        done = subprocess.run(
            command, env=environment, capture_output=True, check=False, timeout=_GIT_TIMEOUT_SECONDS
        )
        lines = done.stdout.decode("utf-8").splitlines()
    except (OSError, subprocess.TimeoutExpired, UnicodeDecodeError):
        return None
    heads = [line.removeprefix(_OID) for line in lines if line.startswith(_OID)]
    if done.returncode != 0 or len(heads) != 1:
        return None
    return heads[0], any(not line.startswith("# ") for line in lines)


def _names(root: Path, arguments: Sequence[str]) -> set[Path]:
    command = [
        _GIT,
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-C",
        str(root),
        *arguments,
    ]
    environment = {key: os.environ[key] for key in _GIT_ENVIRONMENT if key in os.environ}
    try:
        done = subprocess.run(
            command, env=environment, capture_output=True, check=False, timeout=_GIT_TIMEOUT_SECONDS
        )
    except subprocess.TimeoutExpired as error:
        raise CoreError("Git did not list the snapshot files in time") from error
    if done.returncode or len(done.stdout) > 16 << 20:
        raise CoreError("Git could not list the snapshot files within the Explorer limit")
    return {Path(os.fsdecode(name)) for name in done.stdout.split(b"\0") if name}


def tracked_and_unignored(root: Path, *, pathspec: Sequence[str] = ()) -> set[Path]:
    """Name fingerprint inputs without running Git hooks or filesystem monitors."""
    return _names(root, ["ls-files", "--cached", "--others", "--exclude-standard", "-z", *pathspec])


def tracked_at(root: Path, revision: str) -> set[Path]:
    """The files of one commit, named the same way."""
    return _names(root, ["ls-tree", "-r", "--name-only", "-z", revision])


def read_git(
    root: Path,
    arguments: Sequence[str],
    *,
    input_bytes: bytes | None = None,
    output: BinaryIO | None = None,
    diff: bool = False,
) -> bytes:
    """Read Git objects or compare files without external Git drivers."""
    env = {key: os.environ[key] for key in _GIT_ENVIRONMENT if key in os.environ}
    env.update(
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL=os.devnull,
        GIT_NO_LAZY_FETCH="1",
        GIT_CEILING_DIRECTORIES=str(root.parent),
    )
    args = [
        _GIT,
        "--no-optional-locks",
        "--no-replace-objects",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "protocol.allow=never",
        "-C",
        str(root),
        *arguments,
    ]
    try:
        done = subprocess.run(
            args,
            env=env,
            input=input_bytes,
            stdout=subprocess.PIPE if output is None else output,
            stderr=subprocess.PIPE,
            check=False,
            timeout=_GIT_TIMEOUT_SECONDS,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise CoreError(f"Git could not run {arguments[0]}: {error}") from error
    if done.returncode not in ((0, 1) if diff else (0,)):
        detail = done.stderr.decode(errors="replace").strip()
        raise CoreError(f"Git could not run {arguments[0]}: {detail}")
    return done.stdout or b""


def prepare_disposable_git(root: Path) -> None:
    """Commit the files of a disposable scan copy without system config or Git hooks."""
    if (root / ".git").exists():
        raise CoreError("the disposable scan copy already has Git metadata")
    env = {key: os.environ[key] for key in _GIT_ENVIRONMENT if key in os.environ}
    env |= {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
    for args in (
        ("init", "--template=", "--quiet"),
        ("add", "--force", "--all"),
        (
            "-c",
            "user.name=ArchKeel Explorer",
            "-c",
            "user.email=explorer@localhost",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--no-verify",
            "--allow-empty",
            "--quiet",
            "-m",
            "Explorer copy",
        ),
    ):
        try:
            done = subprocess.run(
                [_GIT, "--no-optional-locks", "-C", str(root), *args],
                env=env,
                capture_output=True,
                check=False,
                timeout=_GIT_TIMEOUT_SECONDS,
            )
        except subprocess.TimeoutExpired as error:
            raise CoreError("Git did not prepare the disposable copy in time") from error
        if done.returncode:
            raise CoreError("Git could not prepare the disposable Explorer copy")


@contextmanager
def cancel_on_shutdown(stop: threading.Event) -> Iterator[None]:
    """Limit cancellation to Core calls in the current startup worker."""
    token = _CANCEL.set(stop)
    try:
        yield
    finally:
        _CANCEL.reset(token)


def exchange(
    binary: str,
    kind: str,
    request: bytes,
    stderr_sink: list[bytes] | None = None,
    *,
    arguments: tuple[str, ...] = (),
    output: BinaryIO | None = None,
    max_output_bytes: int | None = None,
) -> tuple[bytes, int]:
    """Run the core with one encoded request and a time limit, and give its standard output and exit
    code. Exit 2 (no frame) is a `CoreError`. A caller that wants the standard error of a run that
    gave a frame (the timings of #659) passes a list; the bytes are appended to it.
    A stream destination keeps large worker output outside the shell heap. Progress is not shown
    here: the caller wraps the call in `scan_progress`, so the line names the scanned root."""
    if max_output_bytes is not None and (max_output_bytes < 1 or output is not None):
        raise ValueError("the output byte limit requires a positive size and a captured response")
    stop = _CANCEL.get()
    if stop is not None and stop.is_set():
        raise CoreError("the scan was cancelled")
    try:
        process = subprocess.Popen(
            [binary, kind, *arguments],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE if output is None else output,
            stderr=subprocess.PIPE,
            start_new_session=sys.platform != "win32",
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
                if line != _HEARTBEAT:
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
        sleep(min(0.05, _TIMEOUT_SECONDS / 4))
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
        message = gap.reason if gap else stderr.decode("utf-8", errors="replace").strip()[-2000:]
        raise CoreError(f"the core refused the request (exit 2): {message}", gap=gap)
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
