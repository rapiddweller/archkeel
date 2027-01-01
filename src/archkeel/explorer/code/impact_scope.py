# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the test-inclusive code index for impact analysis."""

from __future__ import annotations

import hashlib
import shutil
import stat
from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path
from threading import Lock

from ...exchange.core_binding import ProjectRoot
from ..publish.current_store import CodeIdentity, InputCheck, current_store
from ..snapshot.core_explorer_identity import (
    CARGO_LOCK,
    CARGO_MANIFEST,
    build_allowed,
)
from ..source.impact_git import ImpactSnapshot, open_regular

_CARGO_INPUTS = {CARGO_MANIFEST, CARGO_LOCK, "config.toml", "config"}


def stage_local_lock(diff: ImpactSnapshot) -> bool:
    """Hold an ignored Cargo lock constant across a local source-only comparison."""
    if not build_allowed():
        return False
    if any(
        name and Path(name).name in _CARGO_INPUTS
        for change in diff.changes
        for name in (change.before_path, change.after_path)
    ):
        return False
    source = diff.after_root / CARGO_LOCK
    target = diff.before_root / CARGO_LOCK
    if not (diff.before_root / CARGO_MANIFEST).is_file() or target.exists() or target.is_symlink():
        return False
    try:
        info = source.lstat()
    except FileNotFoundError:
        return False
    if not stat.S_ISREG(info.st_mode):
        raise ValueError("expected a regular Cargo.lock")
    with open_regular(source, info) as stream, target.open("xb") as copy:
        shutil.copyfileobj(stream, copy)
    return True


def prepare_scan_store(
    project: ProjectRoot, binary: Path, check: InputCheck, lease: ExitStack, *, system: bool
) -> Path:
    """Publish the project scan store alone. It answers first while the code index builds."""
    return current_store(
        project, binary, discovery=not system, system=system, check=check, lease=lease
    ).base_path


def prepare_code_index(
    project: ProjectRoot,
    binary: Path,
    check: InputCheck,
    lease: ExitStack,
    *,
    cache: Path | None,
    system: bool,
) -> tuple[Path, Path, CodeIdentity]:
    """Collect and publish the Rust Base + Code store via `shell-publish`."""
    store = current_store(
        project,
        binary,
        discovery=not system,
        system=system,
        code_layer=True,
        cache=cache,
        check=check,
        lease=lease,
    )
    if store.code_path is None or store.code_key is None:
        raise ValueError("Rust Code store was not created for the code index")
    return store.base_path, store.code_path, CodeIdentity(store.identity(), store.code_key)


@dataclass(frozen=True)
class PublishedIndex:
    """Published Base + Code store paths paired with their verified code identity."""

    files: tuple[Path, Path]
    identity: CodeIdentity


@dataclass(frozen=True)
class LeasedSlot:
    """Immutable handle to a ref-counted lease entry owned by `_ActiveCodeLease`."""

    index: PublishedIndex
    token: int


def code_handle(base_path: Path, code_path: Path) -> str:
    """Return the stable snapshot handle for one Base + Code store pair."""
    pair = f"{base_path.parent.name}:{base_path.stem}:{code_path.stem}"
    return hashlib.sha256(pair.encode()).hexdigest()


def open_active_lease() -> _ActiveCodeLease:
    """Create the active worktree code-index lease manager for one connection."""
    return _ActiveCodeLease()


class _ActiveCodeLease:
    """Own the active code index lease, monotonic publish order, and close gate."""

    def __init__(self) -> None:
        self._lock = Lock()
        self._active: tuple[CodeIdentity, LeasedSlot, tuple[str, int]] | None = None
        self._leases: dict[int, tuple[ExitStack, int]] = {}
        self._publish_seq = 0
        self._closed = False
        self._issued: dict[str, tuple[Path, Path] | None] = {}

    def _retain_locked(self, token: int) -> None:
        lease, refs = self._leases[token]
        self._leases[token] = (lease, refs + 1)

    def _release_locked(self, token: int) -> ExitStack | None:
        entry = self._leases.get(token)
        if entry is None:
            return None
        lease, refs = entry
        if refs <= 1:
            del self._leases[token]
            return lease
        self._leases[token] = (lease, refs - 1)
        return None

    def close(self) -> None:
        """Stop new installs, clear active state, and close the active lease if unreferenced."""
        with self._lock:
            self._closed = True
            lease = (
                self._release_locked(self._active[1].token) if self._active is not None else None
            )
            self._active = None
            self._issued.clear()
        if lease is not None:
            lease.close()

    def published(self) -> CodeIdentity | None:
        """Return the currently active code identity, if any."""
        with self._lock:
            return None if self._active is None else self._active[0]

    def is_active(self, index: PublishedIndex) -> bool:
        """Return True when `index` is the currently active code snapshot."""
        with self._lock:
            return self._active is not None and self._active[1].index == index

    def _issue_locked(self, base_path: Path, code_path: Path) -> None:
        handle = code_handle(base_path, code_path)
        pair = base_path, code_path
        if handle not in self._issued:
            self._issued[handle] = pair
        elif self._issued[handle] != pair:
            self._issued[handle] = None

    def issue(self, base_path: Path, code_path: Path) -> None:
        """Record a snapshot pair under its handle while the lease manager is open."""
        with self._lock:
            if not self._closed:
                self._issue_locked(base_path, code_path)

    def bound(self, handle: str) -> tuple[Path, Path]:
        """Resolve an issued snapshot handle whose files still exist on disk."""
        with self._lock:
            pair = self._issued.get(handle)
        if pair is None or not all(path.is_file() for path in pair):
            raise ValueError("unknown or expired code snapshot")
        return pair

    def get_active(self, identity: CodeIdentity, *, retain: bool) -> LeasedSlot | None:
        """Return the active slot if it matches `identity`, optionally retaining a reader ref."""
        with self._lock:
            if self._closed:
                raise ValueError("code index is closed")
            if self._active is not None and self._active[0] == identity:
                slot = self._active[1]
                if retain:
                    self._retain_locked(slot.token)
                return slot
            return None

    def publish(
        self,
        check: InputCheck,
        build: Callable[[ExitStack], tuple[Path, Path, CodeIdentity]],
        *,
        retain: bool = False,
    ) -> LeasedSlot:
        """Publish and install a newer code index, closing replaced or rejected leases."""
        with self._lock:
            if self._closed:
                raise ValueError("code index is closed")
            self._publish_seq += 1
            token = self._publish_seq
            order = (check.checked_at, token)
        previous: ExitStack | None = None
        with ExitStack() as lease:
            base_path, code_path, built = build(lease)
            index = PublishedIndex((base_path, code_path), built)
            with self._lock:
                if self._closed:
                    raise ValueError("code index is closed")
                if self._active is not None and self._active[0] == check.identity():
                    slot = self._active[1]
                    if retain:
                        self._retain_locked(slot.token)
                    return slot
                if self._active is not None and order < self._active[2]:
                    # Keep the newer active index; caller retains its own lease only if requested.
                    if retain:
                        self._leases[token] = (lease.pop_all(), 1)
                    return LeasedSlot(index, token)
                self._leases[token] = (lease.pop_all(), 2 if retain else 1)
                slot = LeasedSlot(index, token)
                previous = self._release_locked(self._active[1].token) if self._active else None
                self._active = check.identity(), slot, order
                self._issue_locked(base_path, code_path)
        if previous is not None:
            previous.close()
        return slot

    def release(self, slot: LeasedSlot) -> None:
        """Release one reader reference and close the lease once no references remain."""
        with self._lock:
            lease = self._release_locked(slot.token)
        if lease is not None:
            lease.close()
