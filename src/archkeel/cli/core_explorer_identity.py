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
from collections.abc import Callable, Mapping
from pathlib import Path

from archkeel.explorer.snapshot.store import SnapshotIdentity, open_snapshot, read_snapshot_context

from .core_binary import locate_core
from .core_binding import ProjectRoot
from .core_frame import CoreError
from .native_scan import identity, tracked_and_unignored

# The name of the switch in `src/native/collect/src/typescript_declarations.rs` (AD-3420).
ALLOW_TYPESCRIPT = "ARCHKEEL_ALLOW_TYPESCRIPT"
CONNECTORS = ".archkeel.connectors.json"
# The name of the switch in `src/native/collect/src/rustc_facts_preparation.rs` (AD-1130).
_ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"


_FingerprintResult = SnapshotIdentity | tuple[SnapshotIdentity, Mapping[str, str]] | None


def _unpack_fingerprint(
    fingerprint: Callable[[], _FingerprintResult] | None,
) -> tuple[SnapshotIdentity | None, Mapping[str, str] | None]:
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


def _fingerprint(
    project: ProjectRoot, binary: Path, *, discovery: bool = False, system: bool = False
) -> tuple[SnapshotIdentity, dict[str, str]]:
    # Saving a checked story or the sidecar of proposals does not change the architecture that
    # they describe; the sidecar names the identity of the measurement and cannot be inside it.
    inputs = (
        "--",
        ".",
        ":(exclude,glob).archkeel/stories/*.story.json",
        ":(exclude).archkeel.draft.json",
    )
    state = identity(project.path, pathspec=inputs)
    if state is None:
        raise CoreError("the Explorer needs a Git work tree with a commit")
    files = tracked_and_unignored(project.path, pathspec=inputs) | {Path(project.config)}
    if system:
        files.add(Path(CONNECTORS))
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
            digests[name.as_posix()] = _file_digest(file, info)
        elif stat.S_ISDIR(info.st_mode):
            digests[name.as_posix()] = "directory"
        else:
            raise CoreError("the Explorer snapshot contains an unsupported file")
    source = hashlib.sha256(json.dumps([state[1], digests], sort_keys=True).encode()).hexdigest()
    # The operator switch of the TypeScript provider changes the facts of the same inputs (AD-3420).
    typescript = os.environ.get(ALLOW_TYPESCRIPT) == "1" and _compiler_version(project)
    # The operator switch for Rust compiler facts changes the facts of the same inputs (AD-1130).
    allow_build = os.environ.get(_ALLOW_BUILD) == "1"
    # Include system scope in the identity so a part scan never collides with a full-system scan.
    contract = hashlib.sha256(
        json.dumps(
            [project.config, _file_digest(binary), discovery, typescript, allow_build, system]
        ).encode()
    ).hexdigest()
    return SnapshotIdentity(state[0], contract, source), digests


def _compiler_version(project: ProjectRoot) -> str:
    """The digest of the `typescript` package that the provider finds, or "none" (AD-3420).

    The provider resolves the package from the folder of the configured tsconfig with the rules
    of Node: `node_modules` of that folder, then of each folder above it.
    """
    start = (project.path / project.tsconfig()).parent
    for folder in (start, *start.parents):
        manifest = folder / "node_modules" / "typescript" / "package.json"
        if manifest.is_file():
            return hashlib.sha256(manifest.read_bytes()).hexdigest()
    return "none"


def current_identity(
    project: ProjectRoot, binary: Path, *, discovery: bool = False, system: bool = False
) -> SnapshotIdentity | None:
    """Recompute the snapshot identity, or make no freshness claim."""
    try:
        return _fingerprint(project, binary, discovery=discovery, system=system)[0]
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
        return _fingerprint(project, binary or locate_core(), discovery=discovery, system=system)
    except (CoreError, OSError, ValueError, sqlite3.Error):
        return None
