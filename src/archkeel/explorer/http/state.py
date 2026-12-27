# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The state of one Studio server: its session, its locks and the hooks of its launch."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from threading import Lock

from ..query.startup import SnapshotSession
from ..snapshot.core_explorer_identity import FingerprintResult
from .callers import ReadCallers


class StudioState(SnapshotSession):
    """Mutable server state, separate from the inheritance of ThreadingHTTPServer."""

    def __init__(
        self,
        path: Path | None,
        root: Path,
        confirm: Callable[[], None] | None = None,
        fingerprint: Callable[[], FingerprintResult] | None = None,
        core: Callable[[], Path] | None = None,
        token: str | None = None,
        reasons: dict[Path, str] | None = None,
    ) -> None:
        self.callers: ReadCallers | None = None  # set by a live launch
        self.token = token  # the secret of `--restart`; None when the Studio is not recorded
        super().__init__(path, reasons)
        self.root = root
        self.confirm = confirm
        self.fingerprint = fingerprint
        self.core = core
        self.write_lock = Lock()
        self.chat_lock = Lock()


def run_rescan(state: StudioState, *, collect_compiler_facts: bool = False) -> str | None:
    """Return the published snapshot ID, or None if a scan is already running."""
    with state.rescan_turn() as free:
        if not free:
            return None
        with state.write_lock:
            return state.run_rescan(collect_compiler_facts=collect_compiler_facts).stem
