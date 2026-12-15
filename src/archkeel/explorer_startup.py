# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Snapshot publication and rescan state for Studio and MCP."""

from collections.abc import Callable, Sequence
from concurrent.futures import Future, ThreadPoolExecutor
from contextlib import ExitStack
from enum import StrEnum
from pathlib import Path
from threading import Event, Lock
from time import monotonic

from .cli.native_scan import cancel_on_shutdown
from .explorer.snapshot.runs import Run
from .explorer_comparison import compare_verification
from .explorer_map import MapScopePages
from .explorer_projections import ProjectionCache
from .explorer_source import Row


class ScanPhase(StrEnum):
    """Ordered steps the shell can observe on both live scan paths."""

    PREPARE = "Checking project files"
    SCAN = "Scanning the project"
    PUBLISH = "Building the snapshot"


class ScanState(StrEnum):
    """Reasons a client cannot use the snapshot yet."""

    PENDING = "pending"
    FAILED = "failed"


class SnapshotSession:
    """Publish a snapshot with its run history and caches as one generation."""

    def __init__(self, path: Path | None) -> None:
        self._snapshot = path
        self.startup: Future[str | None] | None = None
        self._retry: Callable[[], Future[str | None]] | None = None
        self._lock = Lock()
        self.rescan_lock = Lock()
        self._publish: Callable[[], tuple[Path, Sequence[Run]]] | None = None
        self.runs: tuple[Run, ...] = ()
        self.map_pages = MapScopePages()
        self.verification_cache = ProjectionCache()
        self.phase = ScanPhase.PREPARE
        self._started = monotonic()

    @property
    def snapshot(self) -> Path:
        """Return the snapshot path for the current run."""
        if self._snapshot is None:
            raise ValueError("No snapshot published")
        return self._snapshot

    @snapshot.setter
    def snapshot(self, path: Path) -> None:
        self._snapshot = path

    def current(self, expected: str | None = None) -> tuple[Path, MapScopePages, ProjectionCache]:
        """Return one generation or refuse a stale selection."""
        if reason := self.unavailable():
            raise ValueError(reason["message"])
        with self._lock:
            if expected is not None and expected != self.snapshot.stem:
                raise ValueError("snapshot changed; refresh the evidence")
            return self.snapshot, self.map_pages, self.verification_cache

    def comparison(self) -> Row:
        """Compare findings and coverage before and after a rescan of this session.

        A missing finding does not prove a fix. Inspect both stored revisions and coverage.
        """
        with self.rescan_lock:
            path, _, cache = self.current()
            previous = self.runs[-2].path if len(self.runs) >= 2 else None
            return compare_verification(path, previous, cache=cache)

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        initial_runs: Sequence[Run],
    ) -> None:
        """Install the publisher and its first run."""
        with self._lock:
            self.runs = tuple(initial_runs)
            self._publish = publish

    def can_rescan(self) -> bool:
        """Check whether the publisher is installed."""
        return self._publish is not None

    def run_rescan(self) -> Path:
        """Swap both caches and the run history after publication succeeds."""
        publish = self._publish
        if publish is None:
            raise ValueError("rescan is not configured")
        path, kept_runs = publish()
        with self._lock:
            self.map_pages = MapScopePages()
            self.verification_cache = ProjectionCache()
            self.runs = tuple(kept_runs)
            self.snapshot = path
        return path

    def start(
        self,
        lease: ExitStack,
        initialize: Callable[[ExitStack], None],
        report: Callable[[str], None] | None = None,
    ) -> None:
        """Run the initial publisher within the lifetime of the transport."""
        # Join the writer before closing its leases, also on transport cancellation.
        snapshots = lease.enter_context(ExitStack())
        worker = lease.enter_context(ThreadPoolExecutor(max_workers=1))
        stop = Event()
        lease.callback(stop.set)

        def publish() -> str | None:
            try:
                with cancel_on_shutdown(stop), ExitStack() as attempt:
                    initialize(attempt)
                    if self._snapshot is None:
                        raise ValueError("No snapshot published")
                    snapshots.enter_context(attempt.pop_all())
            except Exception as error:  # noqa: BLE001 - do not retain scan frames in the future
                message = f"Initial scan failed: {error}"
                if report is not None:
                    report(message)
                return message
            return None

        self._retry = lambda: worker.submit(publish)
        self.startup = self._retry()

    def retry_failed(self) -> None:
        """Let concurrent browser tabs share one new attempt after a failure."""
        with self._lock:
            blocked = self.unavailable()
            if blocked and blocked["scan_state"] == ScanState.FAILED and self._retry:
                self.phase = ScanPhase.PREPARE
                self._started = monotonic()
                self.startup = self._retry()

    def progress(self, root: Path) -> dict[str, str | int | list[ScanPhase]]:
        """Report elapsed seconds, not an estimate of remaining work."""
        stages = list(ScanPhase)
        return {
            "project": root.name or str(root),
            "stages": stages,
            "current": stages.index(self.phase),
            "elapsed": int(monotonic() - self._started),
        }

    def unavailable(self) -> dict[str, str] | None:
        """Return a refusal until the initial publisher succeeds."""
        startup = self.startup
        if startup is not None and startup.done():
            if message := startup.result():
                return {"scan_state": ScanState.FAILED, "message": message}
        elif startup is not None or self._snapshot is None:
            return {
                "scan_state": ScanState.PENDING,
                "message": f"Snapshot pending. {self.phase}.",
            }
        return None
