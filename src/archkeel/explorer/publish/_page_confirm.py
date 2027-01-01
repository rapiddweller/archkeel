# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Confirm displayed Explorer page identity inside `shell-publish`."""

from __future__ import annotations

import sqlite3
import stat
from collections.abc import Callable
from contextlib import AbstractContextManager, ExitStack
from pathlib import Path
from threading import Lock

from ...exchange.core_json import CoreError, as_object, as_text
from ..snapshot.store import (
    SnapshotContext,
    SnapshotIdentity,
    open_snapshot,
    read_snapshot_context,
    snapshot_lease,
)

_PAGE_CHANGED = "the project changed after the Explorer scan; run explore again"
_PageKey = tuple[Path, int, int, int, int]
_PAGE_CONTEXTS: dict[_PageKey, SnapshotContext] = {}
_PAGE_CONTEXTS_LOCK = Lock()
_LeaseFn = Callable[[Path], AbstractContextManager[object]]


def pin_existing_store(
    path: Path,
    code_path: Path | None,
    lease: ExitStack | None,
    *,
    lease_fn: _LeaseFn = snapshot_lease,
) -> SnapshotIdentity | None:
    """Pin an existing store before checking presence so concurrent eviction cannot race."""
    if not path.is_file() or (code_path is not None and not code_path.is_file()):
        return None
    with ExitStack() as pinned:
        pinned.enter_context(lease_fn(path))
        if code_path is not None:
            pinned.enter_context(lease_fn(code_path))
        if not path.is_file() or (code_path is not None and not code_path.is_file()):
            return None
        with open_snapshot(path) as db:
            context = read_snapshot_context(db)
        if context is None:
            return None
        if lease is not None:
            lease.enter_context(pinned.pop_all())
        return context.identity


def snapshot_identity_of(
    path: Path,
    code_path: Path | None,
    lease: ExitStack | None,
    *,
    lease_fn: _LeaseFn = snapshot_lease,
) -> SnapshotIdentity:
    """Lease `path` (and optional `code_path`) and read its verified snapshot identity."""
    if lease is not None:
        lease.enter_context(lease_fn(path))
        if code_path is not None:
            lease.enter_context(lease_fn(code_path))
    with open_snapshot(path) as db:
        context = read_snapshot_context(db)
    if context is None:
        raise CoreError("incomplete Rust store snapshot")
    return context.identity


def _page_key(resolved: Path) -> _PageKey | None:
    try:
        st = resolved.stat()
    except OSError:
        return None
    if not stat.S_ISREG(st.st_mode):
        return None
    return (resolved, st.st_dev, st.st_ino, st.st_mtime_ns, st.st_size)


def read_page_context(page: Path) -> SnapshotContext | None:
    """Return cached immutable `SnapshotContext` for `page`, or None if `page` is not a snapshot."""
    try:
        resolved = page.resolve()
    except OSError:
        return None
    key = _page_key(resolved)
    if key is None:
        return None
    with _PAGE_CONTEXTS_LOCK:
        cached = _PAGE_CONTEXTS.get(key)
    if cached is not None:
        return cached
    try:
        with open_snapshot(resolved) as db:
            context = read_snapshot_context(db)
    except (OSError, ValueError, sqlite3.Error):
        return None
    if context is None:
        return None
    # Only cache when the file metadata stayed stable across the read.
    if _page_key(resolved) == key:
        with _PAGE_CONTEXTS_LOCK:
            if len(_PAGE_CONTEXTS) >= 16:
                _PAGE_CONTEXTS.clear()
            _PAGE_CONTEXTS[key] = context
    return context


def needs_verification_identity(
    context: SnapshotContext | None, *, system: bool, config_path: str
) -> bool:
    """Return True when a single-project verification snapshot can reuse the discovery check."""
    return (
        context is not None
        and not context.discovery
        and not context.system_mode
        and not system
        and context.config_path == config_path
    )


def parse_verification_identity(
    data: dict[str, object], required_text: Callable[[dict[str, object], str], str]
) -> SnapshotIdentity | None:
    """Parse optional single-project verification identity from a discovery `check-identity`."""
    if "verification_identity" not in data:
        return None
    verif = as_object(data["verification_identity"], "verification_identity")
    return SnapshotIdentity(
        as_text(verif.get("git_head"), "verification_identity.git_head"),
        required_text(verif, "decision_key"),
        required_text(verif, "evidence_key"),
    )


def emit_page_change(
    context: SnapshotContext | None,
    live_discovery: SnapshotIdentity,
    live_verification: SnapshotIdentity | None,
    *,
    system: bool,
    config_path: str,
    on_page_change: Callable[[str | None], None] | None,
    fallback_check: Callable[[], SnapshotIdentity | None],
) -> None:
    """Report the page-change notice when a caller asked to confirm a displayed snapshot."""
    if context is None or on_page_change is None:
        return
    on_page_change(
        confirm_page_change(
            context,
            live_discovery,
            live_verification,
            system=system,
            config_path=config_path,
            fallback_check=fallback_check,
        )
    )


def confirm_page_change(
    context: SnapshotContext,
    live_discovery: SnapshotIdentity,
    live_verification: SnapshotIdentity | None,
    *,
    system: bool,
    config_path: str,
    fallback_check: Callable[[], SnapshotIdentity | None],
) -> str | None:
    """Compare `context` against the live identities measured by the single `check-identity`."""
    if context.config_path != config_path:
        probed = fallback_check()
        return None if probed == context.identity else _PAGE_CHANGED
    if context.discovery == (not system) and context.system_mode == system:
        live: SnapshotIdentity | None = live_discovery
    elif not context.discovery and not context.system_mode and not system:
        live = live_verification
    else:
        probed = fallback_check()
        return None if probed == context.identity else _PAGE_CHANGED
    if live == context.identity:
        return None
    if (
        not context.discovery
        and live is not None
        and context.identity.source == live.source
        and context.identity.contract != live.contract
    ):
        # A verification snapshot built with compiler facts checks `allow_build=True`.
        probed = fallback_check()
        return None if probed == context.identity else _PAGE_CHANGED
    return _PAGE_CHANGED
