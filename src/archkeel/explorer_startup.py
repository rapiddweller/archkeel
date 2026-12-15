# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""First snapshot publication for Studio and MCP. A running scan is not an empty result."""

from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from contextlib import ExitStack
from enum import StrEnum
from pathlib import Path
from threading import Event, Lock
from time import monotonic

from .cli.native_scan import cancel_on_shutdown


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
    """Keep the first snapshot private until its publisher has finished."""

    def __init__(self, path: Path | None) -> None:
        self._snapshot = path
        self.startup: Future[str | None] | None = None
        self._retry: Callable[[], Future[str | None]] | None = None
        self._lock = Lock()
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
