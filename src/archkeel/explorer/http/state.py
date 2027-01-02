# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The state of one Studio server: its session, its locks and the hooks of its launch."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from threading import Lock
from urllib.parse import parse_qsl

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


def parse_api_args(operation: str, query_string: str) -> dict[str, object]:
    """Parse HTTP query parameters, allowing repeated `expanded` only on `map`."""
    # `expanded_arg` caps `expanded` at 32 IDs, reserving the other 32 slots for cursor and filters.
    limit = 64 if operation == "map" else 12
    pairs = parse_qsl(query_string, keep_blank_values=True, max_num_fields=limit)
    arguments: dict[str, object] = {}
    expanded: list[str] = []
    for key, value in pairs:
        if operation == "map" and key == "expanded":
            if not value or len(value) > 4096:
                raise ValueError("invalid expanded")
            if value not in expanded:
                expanded.append(value)
            continue
        if key in arguments:
            raise ValueError("repeated argument")
        arguments[key] = value
    if expanded:
        arguments["expanded"] = expanded
    return arguments


def run_rescan(state: StudioState, *, collect_compiler_facts: bool = False) -> str | None:
    """Return the published snapshot ID, or None if a scan is already running."""
    with state.rescan_turn() as free:
        if not free:
            return None
        with state.write_lock:
            return state.run_rescan(collect_compiler_facts=collect_compiler_facts).stem
