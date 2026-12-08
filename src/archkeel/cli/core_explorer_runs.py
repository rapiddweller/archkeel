# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The runs that one Studio served: each scan with the revision of the Contract that it evaluated.

A rescan publishes a new snapshot through the one scan path. The earlier snapshots stay leased, so
Studio can show the previous run beside the current one. Nothing here evaluates and nothing here
calculates a revision.
"""

from __future__ import annotations

from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

from archkeel.explorer_map import MapScopePages
from archkeel.explorer_store import SnapshotIdentity

from .core_explorer_http import _ExplorerServer

KEPT = 2  # the before and after workflow needs the current run and the one before it


@dataclass(frozen=True)
class Run:
    """One snapshot that the server served, and when it was published. The revision that a run
    evaluated is in its own frame (`revision.contract_revision`): nothing here derives one.
    `lease` holds the snapshot on disk; closing it frees the snapshot."""

    path: Path
    at: float
    lease: ExitStack | None = None


def _run(path: Path, lease: ExitStack | None = None) -> Run:
    return Run(path, path.stat().st_mtime, lease)


def attach_rescan(
    server: _ExplorerServer,
    rescan: Callable[[ExitStack], tuple[Path, SnapshotIdentity]],
    later: ExitStack,
    on_published: Callable[[SnapshotIdentity], None] = lambda _: None,
) -> None:
    """Give the server its first run and its rescan: the one scan path, run again.

    The server keeps the last `KEPT` runs. A run that falls out of the list is released at once."""
    server.runs = [_run(server.snapshot)]
    later.callback(lambda: [run.lease.close() for run in server.runs if run.lease])

    def publish_again() -> str:
        lease = ExitStack()
        path, identity = rescan(lease)
        on_published(identity)
        server.runs.append(_run(path, lease))
        for dropped in server.runs[:-KEPT]:
            if dropped.lease:
                dropped.lease.close()
        server.runs = server.runs[-KEPT:]
        server.snapshot = path
        server.map_pages = MapScopePages()
        return path.stem

    server.rescan = publish_again
