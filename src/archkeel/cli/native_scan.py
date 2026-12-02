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
from pathlib import Path
from time import monotonic, sleep
from typing import BinaryIO, Final, TextIO

from .core_frame import read_refusal
from .core_json import CoreError, CoreExit

SCAN_PROTOCOL: Final = "archkeel-core-scan-1"
# The core writes `HEARTBEAT` on standard error when the run made progress (AD-2380). The shell
# stops it after `_TIMEOUT_SECONDS` of silence, so a long cold compiler-facts build is no timeout
# and a hung collector is. The ceiling bounds a core that moves and never answers.
_HEARTBEAT: Final = b"archkeel-core-heartbeat\n"
_TIMEOUT_SECONDS: Final = 600
_CEILING_SECONDS: Final = 2 * 3600
# Git calls have no heartbeat: they keep one fixed limit.
_GIT_TIMEOUT_SECONDS: Final = 1800
# The fixed executable and the environment names of `native/collect/src/git.rs`, never `PATH`.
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


def tracked_and_unignored(root: Path, *, pathspec: Sequence[str] = ()) -> set[Path]:
    """Name fingerprint inputs without running Git hooks or filesystem monitors."""
    command = [
        _GIT,
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-C",
        str(root),
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
        *pathspec,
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


def ignored_by(root: Path, paths: Sequence[str]) -> dict[str, str]:
    """For each path that a Git ignore rule covers: `FILE:LINE` of the rule (`git check-ignore`).

    A path that is not covered, and any failure of Git, gives no entry: the text then says less,
    never something false.
    """
    if not paths:
        return {}
    command = [_GIT, "--no-optional-locks", "-C", str(root), "check-ignore", "-v", "-z", "--stdin"]
    environment = {key: os.environ[key] for key in _GIT_ENVIRONMENT if key in os.environ}
    try:
        done = subprocess.run(
            command,
            env=environment,
            input="\0".join(paths).encode("utf-8"),
            capture_output=True,
            check=False,
            timeout=_GIT_TIMEOUT_SECONDS,
        )
    except (OSError, subprocess.TimeoutExpired):
        return {}
    fields = done.stdout.decode("utf-8", "replace").split("\0")
    found: dict[str, str] = {}
    for source, line, _pattern, path in zip(*[iter(fields)] * 4, strict=False):
        if source:
            found[path] = f"{source}:{line}"
    return found


def exchange(
    binary: str,
    kind: str,
    request: bytes,
    stderr_sink: list[bytes] | None = None,
    *,
    arguments: tuple[str, ...] = (),
    output: BinaryIO | None = None,
) -> tuple[bytes, int]:
    """Run the core with one encoded request and a time limit, and give its standard output and exit
    code. Exit 2 (no frame) is a `CoreError`. A caller that wants the standard error of a run that
    gave a frame (the timings of #659) passes a list; the bytes are appended to it.
    A stream destination keeps large worker output outside the shell heap. Progress is not shown
    here: the caller wraps the call in `scan_progress`, so the line names the scanned root."""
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

    def read_stderr() -> None:
        assert process.stderr is not None
        for line in process.stderr:
            last_beat[0] = monotonic()
            if line != _HEARTBEAT:
                errors.append(line)

    def read_stdout() -> None:
        assert process.stdout is not None
        pieces["out"] = process.stdout.read()

    def write_stdin() -> None:
        assert process.stdin is not None
        try:
            process.stdin.write(request)
            process.stdin.close()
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
        if silent or now - started > _CEILING_SECONDS:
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
            what = f"{_TIMEOUT_SECONDS} s of silence" if silent else f"{_CEILING_SECONDS} s"
            raise CoreError(f"the core did not answer in {what}")
        sleep(min(0.05, _TIMEOUT_SECONDS / 4))
    for thread in threads:
        thread.join()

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
