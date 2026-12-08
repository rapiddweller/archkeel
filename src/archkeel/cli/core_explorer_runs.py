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


@dataclass(frozen=True)
class Run:
    """One snapshot that the server served, and when it was published. The revision that a run
    evaluated is in its own frame (`revision.contract_digest`): nothing here derives one."""

    path: Path
    at: float


def _run(path: Path) -> Run:
    return Run(path, path.stat().st_mtime)


def attach_rescan(
    server: _ExplorerServer,
    rescan: Callable[[ExitStack], tuple[Path, SnapshotIdentity]],
    later: ExitStack,
    on_published: Callable[[SnapshotIdentity], None] = lambda _: None,
) -> None:
    """Give the server its first run and its rescan: the one scan path, run again."""
    server.runs = [_run(server.snapshot)]

    def publish_again() -> str:
        path, identity = rescan(later)
        on_published(identity)
        server.runs.append(_run(path))
        server.snapshot = path
        server.map_pages = MapScopePages()
        return path.stem

    server.rescan = publish_again
