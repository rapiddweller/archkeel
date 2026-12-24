# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Group the core store timings of each store selection by its root for the MCP session (AD-4467).

The values come from the core `PhaseClock` on the store timing channel. The shell adds no clock.
"""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from contextvars import ContextVar
from enum import StrEnum
from pathlib import Path
from threading import Lock
from typing import Final, TypedDict

from ...exchange.native_scan import observe_store_timings
from ...exchange.timings import STORE_TIMINGS_PROTOCOL, StoreLayer, StoreSample, read_store_sample


class ScanOutcome(StrEnum):
    """The state of one store selection."""

    RUNNING = "running"
    FINISHED = "finished"
    FAILED = "failed"


class SampleRow(TypedDict):
    """One interval sample as the core wrote it."""

    layer: str
    phase: str
    seconds: float


class ScanRow(TypedDict):
    """The stage times of one store selection. `None` means that the stage did not run."""

    outcome: str
    startup_check_seconds: float | None
    base_scan_seconds: float | None
    code_scan_seconds: float | None
    samples: list[SampleRow]
    error: str | None


class ScanTimings(TypedDict):
    """The start-up, the running and the last finished store selection of one root."""

    protocol: str
    clock: str
    unit: str
    start: ScanRow | None
    running: ScanRow | None
    last: ScanRow | None


_STAGES: Final = (
    ("startup_check_seconds", frozenset({StoreLayer.IDENTITY})),
    ("base_scan_seconds", frozenset({StoreLayer.BASE_VERIFICATION, StoreLayer.BASE_DISCOVERY})),
    ("code_scan_seconds", frozenset({StoreLayer.CODE})),
)


class _Scan:
    def __init__(self, root: Path) -> None:
        self.root = root
        self._lock = Lock()
        self._outcome = ScanOutcome.RUNNING
        self._samples: list[StoreSample] = []
        self._error: str | None = None

    def receive(self, line: bytes) -> None:
        if (sample := read_store_sample(line)) is not None:
            with self._lock:
                self._samples.append(sample)

    def fail(self, error: Exception) -> None:
        with self._lock:
            self._error = self._error or str(error)

    def finish(self, outcome: ScanOutcome) -> None:
        with self._lock:
            self._outcome = outcome

    def row(self) -> ScanRow:
        with self._lock:
            outcome, samples, error = self._outcome, tuple(self._samples), self._error
        totals: dict[str, float | None] = {}
        for name, layers in _STAGES:
            seconds = [sample.seconds for sample in samples if sample.layer in layers]
            # An unreadable line can belong to any stage, so no total is complete.
            totals[name] = sum(seconds) if seconds and error is None else None
        return {
            "outcome": outcome,
            "startup_check_seconds": totals["startup_check_seconds"],
            "base_scan_seconds": totals["base_scan_seconds"],
            "code_scan_seconds": totals["code_scan_seconds"],
            "samples": [
                {"layer": sample.layer, "phase": sample.phase, "seconds": sample.seconds}
                for sample in samples
            ],
            "error": error,
        }


_LOCK = Lock()
# Each running selection of a root, oldest first: one ending must not hide another.
_RUNNING: dict[Path, list[_Scan]] = {}
_LAST: dict[Path, _Scan] = {}
_START: dict[Path, _Scan] = {}


_ACTIVE: ContextVar[_Scan | None] = ContextVar("store_selection", default=None)


@contextmanager
def store_selection(root: Path, *, start: bool = False) -> Iterator[None]:
    """Record the store timings of the core calls in this context as one store selection of `root`.

    A nested selection of the same root joins the outer one. A selection of another root, such as
    a peer of a comparison, keeps its own record. `start` marks the start-up scan of a session: it
    stays in `start` when later selections replace `last`."""
    key = root.resolve()
    outer = _ACTIVE.get()
    if outer is not None and outer.root == key:
        yield
        return
    scan = _Scan(key)
    with _LOCK:
        _RUNNING.setdefault(key, []).append(scan)
    token = _ACTIVE.set(scan)
    outcome = ScanOutcome.FAILED
    try:
        with observe_store_timings(scan):
            yield
        outcome = ScanOutcome.FINISHED
    finally:
        _ACTIVE.reset(token)
        scan.finish(outcome)
        with _LOCK:
            running = _RUNNING[key]
            running.remove(scan)
            if not running:
                del _RUNNING[key]
            _LAST[key] = scan
            if start:
                _START[key] = scan


def scan_timings(root: Path) -> ScanTimings:
    """Return the stage times of the start-up, the running and the last finished store selection
    of `root`."""
    key = root.resolve()
    with _LOCK:
        start, last = _START.get(key), _LAST.get(key)
        # The latest of several running selections, such as an early read beside a background build.
        running = _RUNNING[key][-1] if key in _RUNNING else None
    return {
        "protocol": STORE_TIMINGS_PROTOCOL,
        "clock": "monotonic",
        "unit": "seconds",
        "start": start.row() if start is not None else None,
        "running": running.row() if running is not None else None,
        "last": last.row() if last is not None else None,
    }
