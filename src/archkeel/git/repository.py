# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read Git state and prepare isolated scan copies with fixed process limits."""

import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import BinaryIO, Final

# Git calls have no heartbeat: they keep one fixed limit.
_GIT_TIMEOUT_SECONDS: Final = 1800
# Executable and environment from `src/engine/collection/runner/src/git.rs`, never `PATH`.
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
        raise OSError("Git did not list the snapshot files in time") from error
    if done.returncode or len(done.stdout) > 16 << 20:
        raise OSError("Git could not list the snapshot files within the Explorer limit")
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
        raise OSError(f"Git could not run {arguments[0]}: {error}") from error
    if done.returncode not in ((0, 1) if diff else (0,)):
        detail = done.stderr.decode(errors="replace").strip()
        raise OSError(f"Git could not run {arguments[0]}: {detail}")
    return done.stdout or b""


def prepare_disposable_git(root: Path) -> None:
    """Commit the files of a disposable scan copy without system config or Git hooks."""
    if (root / ".git").exists():
        raise OSError("the disposable scan copy already has Git metadata")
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
            raise OSError("Git did not prepare the disposable copy in time") from error
        if done.returncode:
            raise OSError("Git could not prepare the disposable Explorer copy")
