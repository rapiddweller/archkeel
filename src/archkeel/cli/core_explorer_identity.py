# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind an Explorer snapshot to its source files and the core."""

import hashlib
import json
import os
import stat
import sys
import tomllib
from pathlib import Path

from archkeel.explorer_store import SnapshotIdentity

from .core_binary import locate_core
from .core_binding import ProjectRoot
from .core_frame import CoreError
from .native_scan import identity, tracked_and_unignored

# The name of the switch in `native/collect/src/typescript_declarations.rs` (AD-3420).
ALLOW_TYPESCRIPT = "ARCHKEEL_ALLOW_TYPESCRIPT"

_DEFAULT_TSCONFIG = "tsconfig.json"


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
    project: ProjectRoot, binary: Path, *, discovery: bool = False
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
    contract = hashlib.sha256(
        json.dumps([project.config, _file_digest(binary), discovery, typescript]).encode()
    ).hexdigest()
    return SnapshotIdentity(state[0], contract, source), digests


def _compiler_version(project: ProjectRoot) -> str:
    """The digest of the `typescript` package that the provider finds, or "none" (AD-3420).

    The provider resolves the package from the folder of the configured tsconfig with the rules
    of Node: `node_modules` of that folder, then of each folder above it.
    """
    start = (project.path / _tsconfig_of(project)).parent
    for folder in (start, *start.parents):
        manifest = folder / "node_modules" / "typescript" / "package.json"
        if manifest.is_file():
            return hashlib.sha256(manifest.read_bytes()).hexdigest()
    return "none"


def _tsconfig_of(project: ProjectRoot) -> str:
    """The `[scan] tsconfig` of the configuration (`config.rs`), or its default."""
    try:
        with (project.path / project.config).open("rb") as handle:
            scan = tomllib.load(handle).get("scan", {})
    except (OSError, tomllib.TOMLDecodeError):
        return _DEFAULT_TSCONFIG
    value = scan.get("tsconfig") if isinstance(scan, dict) else None
    return value if isinstance(value, str) and value else _DEFAULT_TSCONFIG


def current_identity(
    project: ProjectRoot, binary: Path, *, discovery: bool = False
) -> SnapshotIdentity | None:
    """Recompute the snapshot identity, or make no freshness claim."""
    try:
        return _fingerprint(project, binary, discovery=discovery)[0]
    except (CoreError, OSError, ValueError):
        return None


def configured_identity(root: Path, config: str | None) -> SnapshotIdentity | None:
    """Recompute the identity for an MCP session bound to a configuration."""
    try:
        return current_identity(ProjectRoot.of(root, config), locate_core())
    except (CoreError, OSError, ValueError):
        return None
