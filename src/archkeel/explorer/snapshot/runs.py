# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The runs that one Studio served: each scan with the revision of the Contract that it evaluated.

A rescan publishes a new snapshot through the one scan path. The previous snapshot stays leased, so
Studio can show the previous run beside the current one. Nothing here evaluates and nothing here
calculates a revision.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from contextlib import ExitStack, nullcontext
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol

from archkeel.explorer.snapshot.store import SnapshotIdentity, _replacing

KEPT = 2  # the before and after workflow needs the current run and the one before it


class _RescanTarget(Protocol):
    """Minimal server/session surface that `attach_rescan` wires."""

    @property
    def snapshot(self) -> Path: ...

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        initial_runs: Sequence[Run],
    ) -> None: ...


@dataclass(frozen=True)
class Run:
    """One snapshot that the server served, and when it was published. The revision that a run
    evaluated is in its own frame (`revision.contract_revision`): nothing here derives one.
    `lease` holds the snapshot on disk; closing it frees the snapshot."""

    path: Path
    at: float
    lease: ExitStack | None = None


def attach_rescan(
    server: _RescanTarget,
    rescan: Callable[[ExitStack], tuple[Path, SnapshotIdentity]],
    later: ExitStack,
    on_published: Callable[[Path, SnapshotIdentity], None] | None = None,
) -> None:
    """Give the server its first run and its rescan: the one scan path, run again.

    Pass a dedicated stack with the first lease. It owns the last `KEPT` runs until shutdown."""
    first = server.snapshot
    history = [Run(first, first.stat().st_mtime, later.pop_all())]

    def close_leases() -> None:
        for run in history:
            if run.lease is not None:
                run.lease.close()

    later.callback(close_leases)

    def publish_again() -> tuple[Path, tuple[Run, ...]]:
        lease = ExitStack()
        try:
            oldest = history[0]
            rotation = (
                _replacing(oldest.path, oldest.lease)
                if len(history) == KEPT and oldest.lease and oldest.path != history[-1].path
                else nullcontext()
            )
            with rotation:
                path, identity = rescan(lease)
                run = Run(path, path.stat().st_mtime, lease)
                if on_published is not None:
                    on_published(path, identity)
        except BaseException:
            lease.close()
            raise
        history.append(run)
        for dropped in history[:-KEPT]:
            if dropped.lease:
                dropped.lease.close()
        del history[:-KEPT]
        return path, tuple(history)

    server.set_rescan(publish_again, tuple(history))
