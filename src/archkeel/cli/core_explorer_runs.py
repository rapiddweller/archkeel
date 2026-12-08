# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The runs that one Studio served: each scan with the revision of the Contract that it evaluated.

A rescan publishes a new snapshot through the one scan path. The earlier snapshots stay leased, so
Studio can show the previous run beside the current one. Nothing here evaluates: it records which
revision of the Contract on disk the scan started and ended on, as the Core reads it.
"""

from __future__ import annotations

from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

from archkeel.explorer_map import MapScopePages
from archkeel.explorer_store import SnapshotIdentity

from .core_contract import read_revision
from .core_explorer_http import _ExplorerServer
from .core_json import CoreError


@dataclass(frozen=True)
class Run:
    """One snapshot that the server served. `revision` is None when the scan did not start and end
    on one revision (an edit in between), or the Core could not read one."""

    path: Path
    revision: str | None
    at: float


def document_revision(root: Path, binary: Path) -> str | None:
    """The revision of the Contract on disk, or None when there is no v6 tree to read."""
    try:
        return read_revision(root, binary)
    except (CoreError, OSError):
        return None


def _run(path: Path, revision: str | None) -> Run:
    return Run(path, revision, path.stat().st_mtime)


def attach_rescan(
    server: _ExplorerServer,
    root: Path,
    binary: Path,
    rescan: Callable[[ExitStack], tuple[Path, SnapshotIdentity]],
    later: ExitStack,
    on_published: Callable[[SnapshotIdentity], None] = lambda _: None,
) -> None:
    """Give the server its first run and its rescan: the one scan path, run again."""
    server.runs = [_run(server.snapshot, document_revision(root, binary))]

    def publish_again() -> str:
        before = document_revision(root, binary)
        path, identity = rescan(later)
        after = document_revision(root, binary)
        on_published(identity)
        server.runs.append(_run(path, after if before == after else None))
        server.snapshot = path
        server.map_pages = MapScopePages()
        return path.stem

    server.rescan = publish_again
