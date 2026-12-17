# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind an Explorer snapshot to its source files and the core."""

import hashlib
import json
import os
import sqlite3
import stat
import sys
import time
from collections.abc import Callable, Mapping
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import TypeAlias

from ...exchange.core_binary import locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_json import CoreError
from ...git.repository import identity, tracked_and_unignored
from .store import SnapshotIdentity, open_snapshot, read_snapshot_context

CONNECTORS = ".archkeel.connectors.json"
# The name of the switch in `src/engine/collection/runner/src/rustc_facts_preparation.rs` (AD-1130).
_ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"
CARGO_MANIFEST = "Cargo.toml"
CARGO_LOCK = "Cargo.lock"
_ENABLED = "1"


def build_allowed() -> bool:
    """Only the operator can permit Cargo to run build scripts (AD-1130)."""
    return os.environ.get(_ALLOW_BUILD) == _ENABLED


FingerprintResult: TypeAlias = SnapshotIdentity | tuple[SnapshotIdentity, Mapping[str, str]] | None


def unpack_fingerprint(
    fingerprint: Callable[[], FingerprintResult] | None,
) -> tuple[SnapshotIdentity | None, Mapping[str, str] | None]:
    """Read an optional fingerprint and its optional file digests."""
    value = fingerprint() if fingerprint else None
    return value if isinstance(value, tuple) else (value, None)


def _file_digest(file: Path, info: os.stat_result | None = None) -> str:
    expected = info or file.lstat()
    flags = os.O_RDONLY
    if sys.platform != "win32":
        flags |= os.O_NOFOLLOW | os.O_NONBLOCK
    descriptor = os.open(file, flags)
    with os.fdopen(descriptor, "rb") as opened:
        before = os.fstat(opened.fileno())
        if not stat.S_ISREG(before.st_mode) or (
            before.st_dev,
            before.st_ino,
            before.st_mtime_ns,
            before.st_ctime_ns,
        ) != (expected.st_dev, expected.st_ino, expected.st_mtime_ns, expected.st_ctime_ns):
            raise CoreError("a fingerprint input was replaced or is not a regular file")
        digest = hashlib.file_digest(opened, "sha256").hexdigest()
        after = os.fstat(opened.fileno())
        if (before.st_mtime_ns, before.st_ctime_ns) != (after.st_mtime_ns, after.st_ctime_ns):
            raise CoreError("a fingerprint input changed during the read")
        return digest


Stamp: TypeAlias = tuple[int, int, int, int, int]
# Digests of files that did not change, kept between calls of one long-lived session (#2652).
_DIGESTS: dict[Path, tuple[Stamp, str]] = {}
# Like Git, never trust a stamp that is younger than this. A later write in the same clock tick
# would keep the stamp and change the content.
_SETTLE_NS = 2_000_000_000
# Only POSIX `st_ctime_ns` is the inode change time, which a user cannot set. On Windows it is the
# creation time, so a write keeps it and no stamp proves that a file is unchanged.
_POSIX = os.name == "posix"
_now_ns: Callable[[], int] = time.time_ns


def stamp(info: os.stat_result) -> Stamp:
    """The file facts that change with every write, rename or replacement."""
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def settled(info: os.stat_result) -> bool:
    """Only a POSIX stamp that is old enough proves that no later write keeps it."""
    return _POSIX and _now_ns() - info.st_ctime_ns > _SETTLE_NS


def _digest_of(
    file: Path,
    info: os.stat_result,
    known: dict[Path, tuple[Stamp, str]],
    kept: dict[Path, tuple[Stamp, str]],
) -> str:
    mark = stamp(info)
    hit = known.get(file)
    digest = hit[1] if hit and hit[0] == mark else _file_digest(file, info)
    if settled(info):
        kept[file] = mark, digest
    return digest


def fingerprint(
    project: ProjectRoot, binary: Path, *, discovery: bool = False, system: bool = False
) -> tuple[SnapshotIdentity, dict[str, str]]:
    """Identify the scanned inputs and return their file digests."""
    global _DIGESTS
    # Saving a checked story or the sidecar of proposals does not change the architecture that
    # they describe; the sidecar names the identity of the measurement and cannot be inside it.
    inputs = (
        "--",
        ".",
        ":(exclude,glob).archkeel/stories/*.story.json",
        ":(exclude).archkeel.draft.json",
    )
    allow_build = build_allowed()
    known = _DIGESTS
    kept: dict[Path, tuple[Stamp, str]] = {}
    # Git refreshes its index independently of the content checks. Wait for both before publication.
    with ThreadPoolExecutor(max_workers=1) as worker:
        pending = worker.submit(
            _source_digests, project, inputs, system, discovery and allow_build, known, kept
        )
        state = identity(project.path, pathspec=inputs)
    if state is None:
        raise CoreError("the Explorer needs a Git work tree with a commit")
    digests = pending.result()
    source = hashlib.sha256(json.dumps([state[1], digests], sort_keys=True).encode()).hexdigest()
    core = _digest_of(binary, binary.lstat(), known, kept)
    # Publish the finished table in one step, so a parallel call never reads a half-built one.
    # Only the files of this call stay, so the table cannot outgrow the work tree.
    _DIGESTS = kept
    # Include system scope in the identity so a part scan never collides with a full-system scan.
    contract = hashlib.sha256(
        json.dumps([project.config, core, discovery, allow_build, system]).encode()
    ).hexdigest()
    return SnapshotIdentity(state[0], contract, source), digests


def _source_digests(
    project: ProjectRoot,
    inputs: tuple[str, ...],
    system: bool,
    include_locks: bool,
    known: dict[Path, tuple[Stamp, str]],
    kept: dict[Path, tuple[Stamp, str]],
) -> dict[str, str]:
    files = tracked_and_unignored(project.path, pathspec=inputs) | {Path(project.config)}
    if system:
        files.add(Path(CONNECTORS))
    if include_locks:
        files.update(
            path.with_name(CARGO_LOCK) for path in list(files) if path.name == CARGO_MANIFEST
        )
    digests: dict[str, str] = {}
    total = 0
    for name in sorted(files):
        file = project.path / name
        if name.is_absolute() or ".." in name.parts:
            raise CoreError("an Explorer snapshot path leaves the project root")
        if file.parent.resolve() != file.parent:
            raise CoreError("an Explorer snapshot path has a linked parent")
        try:
            info = file.lstat()
        except FileNotFoundError:
            digests[name.as_posix()] = "missing"
            continue
        if stat.S_ISLNK(info.st_mode):
            digests[name.as_posix()] = "link:" + os.readlink(file)
        elif stat.S_ISREG(info.st_mode):
            total += info.st_size
            if total > 2 << 30:
                raise CoreError("the Explorer snapshot exceeds the 2 GiB fingerprint limit")
            digests[name.as_posix()] = _digest_of(file, info, known, kept)
        elif stat.S_ISDIR(info.st_mode):
            digests[name.as_posix()] = "directory"
        else:
            raise CoreError("the Explorer snapshot contains an unsupported file")
    return digests


def current_identity(
    project: ProjectRoot, binary: Path, *, discovery: bool = False, system: bool = False
) -> SnapshotIdentity | None:
    """Recompute the snapshot identity, or make no freshness claim."""
    try:
        return fingerprint(project, binary, discovery=discovery, system=system)[0]
    except (CoreError, OSError, ValueError):
        return None


def snapshot_identity(
    snapshot: Path,
    root: Path,
    binary: Path | None = None,
    *,
    config: str | None = None,
) -> tuple[SnapshotIdentity, dict[str, str]] | None:
    """Recompute the identity and file digests from the scan context recorded in `snapshot`.

    Shared by Studio HTTP and MCP so both check freshness with the exact same formula. Fails closed
    (`None`) when recorded context is missing or invalid, or when an explicit `config` conflicts
    with the snapshot's recorded config.
    """
    try:
        with open_snapshot(snapshot) as db:
            context = read_snapshot_context(db)
        if context is None:
            return None
        recorded_config, discovery, system = context
        if config is not None and config != recorded_config:
            return None
        project = ProjectRoot.of(root, recorded_config)
        return fingerprint(project, binary or locate_core(), discovery=discovery, system=system)
    except (CoreError, OSError, ValueError, sqlite3.Error):
        return None
