# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Answer searches from the project scan store while the code index builds."""

from __future__ import annotations

from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor, wait
from contextlib import ExitStack
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from threading import Event, Lock
from typing import TypedDict

from ...exchange.core_binding import ProjectRoot
from ...exchange.native_scan import cancel_on_shutdown
from ..publish.current_store import CodeIdentity, InputCheck, StoreState, probe_identity
from ..publish.store_timings import store_selection
from ..records.locations import Row
from ..snapshot.store import open_snapshot
from ..source.call_evidence import CallQuery, DefinitionQuery, read_calls, read_definitions
from .impact_scope import prepare_scan_store


class IndexState(StrEnum):
    """How complete the code index behind an answer is."""

    COMPLETE = "complete"
    # The code index builds: test files and nested definitions can be missing.
    BUILDING = "building"
    # The background build for the current inputs failed; session_info only.
    FAILED = "failed"


class IndexStatus(TypedDict):
    """The code index state of one connection, for session_info."""

    state: IndexState | None
    error: str | None


@dataclass(frozen=True)
class _Build:
    """One background build: its inputs, its result and its stop signal."""

    identity: CodeIdentity
    result: Future[None]
    stop: Event


def open_first_answer(
    project: ProjectRoot,
    binary: Path,
    system: bool,
    build: Callable[[InputCheck], None],
    published: Callable[[], CodeIdentity | None],
) -> _FirstAnswer:
    """Run `build` behind the first answers of a connection whose index `published` names."""
    return _FirstAnswer(project, binary, system, build, published)


class _FirstAnswer:
    """Own the background code index build of one connection and the answers it allows."""

    def __init__(
        self,
        project: ProjectRoot,
        binary: Path,
        system: bool,
        build: Callable[[InputCheck], None],
        published: Callable[[], CodeIdentity | None],
    ) -> None:
        self._project = project
        self._binary = binary
        self._system = system
        self._publish = build
        self._published = published
        # One worker: two code index builds would compete for memory and publish locks.
        self._worker = ThreadPoolExecutor(max_workers=1, thread_name_prefix="archkeel-code")
        self._lock = Lock()
        self._build: _Build | None = None
        self._closed = False

    def answer(self, request: DefinitionQuery | CallQuery, check: InputCheck) -> Row | None:
        """Hits from the project scan store, or None: the request waits.

        None for a fresh code index, after a finished build for these inputs, and without a hit.
        A finished build published the index, or it failed: then the waiting query builds again
        and reports its own error. The absence of a row is decided by the complete index only.
        """
        identity = check.identity()
        if check.code_state is StoreState.FRESH:
            return None
        with self._lock:
            if self._closed:
                return None
            build = self._build
        if (
            build is not None
            and build.identity == identity
            and not build.stop.is_set()
            and build.result.done()
        ):
            return None
        with ExitStack() as lease:
            with store_selection(self._project.path):
                if build is None or build.identity != identity:
                    # No two scans: the build for the old inputs ends before the next one starts.
                    self._stop(build)
                    path = self._prepare(check, lease)
                    with self._lock:
                        if self._closed:
                            return None
                        if self._build is None or self._build.identity != identity:
                            self._submit(check)
                else:
                    path = self._prepare(check, lease)
            with open_snapshot(path) as db:
                if isinstance(request, CallQuery):
                    calls = read_calls(db, request, code_layer=False)
                    found: Row = {
                        **calls,
                        "note": (
                            "These are written calls, target not checked. "
                            "More can follow when the code index is ready, also calls in tests. "
                            'Search again with answer="complete" for the checked callers.'
                        ),
                    }
                    truncated = True if calls["truncated"] else None
                else:
                    found = {**read_definitions(db, request)}
                    truncated = None
        if not found["items"]:
            return None
        return {
            "freshness_checked_at": check.checked_at,
            **found,
            # An early answer can report a known limit, but cannot claim a full list.
            "truncated": truncated,
            "index_state": IndexState.BUILDING,
            "gaps": ["code_index_building"],
        }

    def start(self, check: InputCheck, retry: bool) -> IndexStatus:
        """Start the one build for these inputs and do not wait for it.

        A failed build stays failed until the caller asks for a retry.
        """
        identity = check.identity()
        while True:
            with self._lock:
                if self._closed:
                    return {"state": None, "error": None}
                build = self._build
                if build is not None and build.identity == identity and not build.stop.is_set():
                    if not build.result.done():
                        return {"state": IndexState.BUILDING, "error": None}
                    error = build.result.exception()
                    if error is None:
                        return {"state": IndexState.COMPLETE, "error": None}
                    if not retry:
                        return {"state": IndexState.FAILED, "error": str(error)}
                if check.code_state is StoreState.FRESH:
                    return {"state": IndexState.COMPLETE, "error": None}
                if build is None or build.result.done():
                    self._submit(check)
                    return {"state": IndexState.BUILDING, "error": None}
            # Wait for a previous build for different inputs outside the lock, then re-check.
            self._stop(build)

    def settle(self, identity: CodeIdentity | None = None) -> None:
        """Wait until no background build runs. A build for other inputs stops first."""
        with self._lock:
            if self._closed:
                return
            build = self._build
        if build is None or build.result.done():
            return
        if build.identity != (identity if identity is not None else self._probe()):
            self._stop(build)
        else:
            wait([build.result])

    def status(self) -> IndexStatus:
        """Building while a build runs; else the state of the index for the current inputs.

        The build's store selection closes before its result is done, so `scan_timings.last`
        holds the build when the state leaves "building".
        """
        with self._lock:
            if self._closed:
                return {"state": None, "error": None}
            build = self._build
        if build is not None and not build.result.done():
            return {"state": IndexState.BUILDING, "error": None}
        published = self._published()
        if build is None and published is None:
            return {"state": None, "error": None}
        identity = self._probe()
        if published == identity:
            return {"state": IndexState.COMPLETE, "error": None}
        if build is not None and build.identity == identity and not build.stop.is_set():
            error = build.result.exception()
            if error is not None:
                return {"state": IndexState.FAILED, "error": str(error)}
        return {"state": None, "error": None}

    def close(self) -> None:
        """Stop the running build and its core process."""
        with self._lock:
            self._closed = True
            build = self._build
            self._build = None
        if build is not None:
            build.stop.set()
        self._worker.shutdown(cancel_futures=True)

    def _probe(self) -> CodeIdentity:
        return probe_identity(self._project, self._binary, system=self._system).identity()

    def _prepare(self, check: InputCheck, lease: ExitStack) -> Path:
        return prepare_scan_store(self._project, self._binary, check, lease, system=self._system)

    def _submit(self, check: InputCheck) -> None:
        # Cancel any replaced build under `_lock` so `close()` can never hang on an orphan.
        if self._build is not None:
            self._build.stop.set()
        stop = Event()
        result = self._worker.submit(self._run, check, stop)
        self._build = _Build(check.identity(), result, stop)

    def _run(self, check: InputCheck, stop: Event) -> None:
        if stop.is_set():
            return
        with cancel_on_shutdown(stop):
            self._publish(check)

    @staticmethod
    def _stop(build: _Build | None) -> None:
        """Stop `build` and its core process, and wait until it ends."""
        if build is not None:
            build.stop.set()
            wait([build.result])
