# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Snapshot publication and rescan state for Studio and MCP."""

from collections.abc import Callable, Iterator, Sequence
from concurrent.futures import Future, ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass, field, replace
from enum import StrEnum
from pathlib import Path
from threading import Event, Lock
from time import monotonic

from ...exchange.native_scan import cancel_on_shutdown
from ..map.views import MapScopePages
from ..records.locations import Row
from ..snapshot.runs import Run
from ..snapshot.store import snapshot_lease
from .comparison import compare_verification
from .projections import ProjectionCache


class ScanPhase(StrEnum):
    """Ordered steps the shell can observe on both live scan paths."""

    PREPARE = "Checking project files"
    SCAN = "Scanning the project"
    PUBLISH = "Building the snapshot"


class ScanState(StrEnum):
    """Reasons a client cannot use the snapshot yet."""

    PENDING = "pending"
    FAILED = "failed"


@dataclass(frozen=True, slots=True)
class Generation:
    """Keep the selected run and both caches together for the lifetime of a read."""

    path: Path
    runs: tuple[Run, ...] = ()
    maps: MapScopePages = field(default_factory=MapScopePages)
    cache: ProjectionCache = field(default_factory=ProjectionCache)


class SnapshotSession:
    """Publish a snapshot with its run history and caches as one generation."""

    def __init__(self, path: Path | None, reasons: dict[Path, str] | None = None) -> None:
        self._generation = Generation(path) if path is not None else None
        self.startup: Future[str | None] | None = None
        self._retry: Callable[[], Future[str | None]] | None = None
        self._lock = Lock()
        self._rescan = Lock()
        # A publication can evict the previous file. A reader must not look like a running scan.
        self._history = Lock()
        self._publish: Callable[[], tuple[Path, Sequence[Run]]] | None = None
        self._collect: Callable[[], tuple[Path, Sequence[Run]]] | None = None
        self.phase = ScanPhase.PREPARE
        self._started = monotonic()
        #: Why the scan of a snapshot is a Discovery. A verified snapshot has no entry.
        self.reasons: dict[Path, str] = {} if reasons is None else reasons

    def explain(self, path: Path, operation: str, answer: Row) -> Row:
        """Add why this session has no verdict."""
        reason = self.reasons.get(path)
        if operation == "overview" and reason is not None:
            return answer | {"no_verdict_reason": reason}
        if operation in {"verdict", "verification"} and reason is not None:
            return answer | {"reason": reason}
        return answer

    @property
    def snapshot(self) -> Path:
        """Return the snapshot path for the current run."""
        if self._generation is None:
            raise ValueError("No snapshot published")
        return self._generation.path

    @snapshot.setter
    def snapshot(self, path: Path) -> None:
        self._generation = Generation(path)

    def current(self, expected: str | None = None) -> Generation:
        """Return one generation or refuse a stale selection."""
        if reason := self.unavailable():
            raise ValueError(reason["message"])
        with self._lock:
            assert self._generation is not None
            if expected is not None and expected != self._generation.path.stem:
                raise ValueError("snapshot changed; refresh the evidence")
            return self._generation

    def previous(self, reader: ExitStack) -> Generation | None:
        """Pin and select the preceding file before rotation can evict it."""
        with self._history:
            generation = self.current()
            if len(generation.runs) < 2:
                return None
            preceding = generation.runs[-2].path
            reader.enter_context(snapshot_lease(preceding))
            return replace(generation, path=preceding)

    def history(self, selected: Generation) -> Row:
        """Tell when the selected run was published, and which run the client can compare."""
        runs = selected.runs
        newest = not runs or selected.path == runs[-1].path
        run = (runs[-1] if newest else runs[-2]) if runs else None
        answer: Row = {"run_at": run.at if run else None, "has_previous": len(runs) >= 2}
        if newest and len(runs) >= 2:
            answer["previous_snapshot"] = runs[-2].path.stem
        return answer

    def comparison(
        self, group: str | None = None, cursor: str = "", limit: int | None = None
    ) -> Row:
        """Compare findings and coverage before and after a rescan of this session.

        A missing finding does not prove a fix. Inspect both stored revisions and coverage.
        """
        with self._history:
            generation = self.current()
            runs = generation.runs
            previous = runs[-2].path if len(runs) >= 2 else None
            return compare_verification(
                generation.path,
                previous,
                cache=generation.cache,
                group=group,
                cursor=cursor,
                limit=limit,
            )

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        initial_runs: Sequence[Run],
        collect: Callable[[], tuple[Path, Sequence[Run]]] | None = None,
    ) -> None:
        """Install the publisher and its first run."""
        with self._lock:
            if self._generation is None:
                raise ValueError("No snapshot published")
            self._generation = replace(self._generation, runs=tuple(initial_runs))
            self._publish = publish
            self._collect = collect

    def can_rescan(self) -> bool:
        """Check whether the publisher is installed."""
        return self._publish is not None

    @contextmanager
    def rescan_turn(self) -> Iterator[bool]:
        """Let one caller scan at a time. False: another scan runs, and the caller must not wait."""
        held = self._rescan.acquire(blocking=False)
        try:
            yield held
        finally:
            if held:
                self._rescan.release()

    def run_rescan(self, *, collect_compiler_facts: bool = False) -> Path:
        """Swap both caches and the run history after publication succeeds."""
        publish = self._collect if collect_compiler_facts else self._publish
        if publish is None:
            raise ValueError("rescan is not configured")
        with self._history:
            path, kept_runs = publish()
            with self._lock:
                self._generation = Generation(path, tuple(kept_runs))
        return path

    def started(self) -> bool:
        """True when this session prepares its first snapshot itself."""
        return self.startup is not None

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
                    if self._generation is None:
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
            if self.first_scan_failed() and self._retry:
                self.phase = ScanPhase.PREPARE
                self._started = monotonic()
                self.startup = self._retry()

    def first_scan_failed(self) -> bool:
        """Tell whether the session has no snapshot because its first scan failed."""
        blocked = self.unavailable()
        return blocked is not None and blocked["scan_state"] == ScanState.FAILED

    def retry_first_scan(self) -> None:
        """Read the project again after a failed first scan, and wait for the result."""
        if self.first_scan_failed():
            self.retry_failed()
            if self.startup is not None:
                self.startup.result()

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
        elif startup is not None or self._generation is None:
            return {
                "scan_state": ScanState.PENDING,
                "message": f"Snapshot pending. {self.phase}.",
            }
        return None
