# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build the code index of one connection in the background (AD-4463)."""

from __future__ import annotations

from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from threading import Event
from typing import TypedDict

from ...exchange.native_scan import cancel_on_shutdown
from ..publish.current_store import CodeIdentity


class IndexState(StrEnum):
    """How complete a definition answer is."""

    COMPLETE = "complete"
    # The code index builds: test files and nested definitions can be missing.
    BUILDING = "building"
    # The last code index build for these inputs failed: the same rows can be missing.
    FAILED = "failed"


class IndexStatus(TypedDict):
    """The code index state of one connection, for session_info."""

    state: IndexState | None
    error: str | None


@dataclass(frozen=True)
class EarlyStore:
    """The store of an early definition answer and the state of the code index."""

    path: Path
    checked_at: str | None
    state: IndexState
    error: str | None


def open_index_build(build: Callable[[], None]) -> _IndexBuild:
    """Run `build` in the background for the connection that owns the result."""
    return _IndexBuild(build)


class _IndexBuild:
    """Run at most one code index build at a time and keep the last failure of each input."""

    def __init__(self, build: Callable[[], None]) -> None:
        self._build = build
        # One worker: two code index builds would compete for memory and publish locks.
        self._worker = ThreadPoolExecutor(max_workers=1, thread_name_prefix="archkeel-code")
        self._stop = Event()
        self._pending: tuple[CodeIdentity, Future[None]] | None = None
        # The last work of the worker: while it is not done, a build runs or waits (session_info).
        self._tail: Future[None] | None = None
        self._failure: tuple[CodeIdentity, str] | None = None

    def close(self) -> None:
        """Stop the running build and its core process; a queued build does not start."""
        self._stop.set()
        self._worker.shutdown(cancel_futures=True)

    def early(
        self, identity: CodeIdentity, checked_at: str | None, prepare: Callable[[], Path]
    ) -> EarlyStore | None:
        """Prepare the early store for `identity` and start its build; None when the index answers.

        A failed build stays failed, without a new build, until a waiting query builds again or
        the inputs change.
        """
        failure = self._failure
        error = failure[1] if failure is not None and failure[0] == identity else None
        pending = self._pending
        if error is None and pending is not None and pending[0] == identity and pending[1].done():
            return None
        path = prepare()
        if error is None and (pending is None or pending[0] != identity):
            # Queue the successor first, so the state stays "building" from this submit on.
            self._tail = self._worker.submit(self._run, identity)
            self._pending = identity, self._tail
            if pending is not None:
                pending[1].cancel()
        state = IndexState.BUILDING if error is None else IndexState.FAILED
        return EarlyStore(path, checked_at, state, error)

    def settle(self) -> None:
        """Wait until no build runs. A waiting query then reads or builds the index itself."""
        if self._pending is None:
            return
        (_, build), self._pending = self._pending, None
        # An older build can still run after its successor was cancelled.
        self._tail = self._worker.submit(lambda: None)
        build.cancel()
        self._tail.result()

    def record(self, identity: CodeIdentity, error: Exception | None) -> None:
        """Keep the outcome of a build for `identity`; a success clears an earlier failure."""
        # A build stopped by close() is no failure of the inputs.
        if not self._stop.is_set():
            self._failure = None if error is None else (identity, str(error))

    def status(self, published: bool) -> IndexStatus:
        """Building, failed, complete when `published`, else None: no build ran yet.

        "building" holds from the submit until the worker is idle. The build's store selection
        closes before its future is done, so `scan_timings.last` holds it when the state changes.
        """
        tail = self._tail
        if tail is not None and not tail.done():
            return {"state": IndexState.BUILDING, "error": None}
        if self._failure is not None:
            return {"state": IndexState.FAILED, "error": self._failure[1]}
        return {"state": IndexState.COMPLETE if published else None, "error": None}

    def _run(self, identity: CodeIdentity) -> None:
        try:
            with cancel_on_shutdown(self._stop):
                self._build()
        except Exception as error:
            # The publication records its own outcome; an earlier error keeps the inputs failed.
            self.record(identity, error)
            raise
