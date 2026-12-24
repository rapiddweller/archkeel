# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish immutable Rust Base (and optional Code) snapshots via `archkeel-core scan --store`."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from contextlib import ExitStack
from pathlib import Path

from ...exchange.core_binary import locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_frame import CoreFrame
from ...exchange.native_scan import SCAN_PROTOCOL
from ..query.startup import SnapshotSession
from ..snapshot.store import SnapshotIdentity
from .current_store import (
    CurrentStore,
    check_store_identity,
    current_store,
    publish_rust_store,
)
from .target_refusal import TargetRefused

__all__ = [
    "CurrentStore",
    "TargetRefused",
    "check_store_identity",
    "current_store",
    "prepare_snapshot",
    "prepare_target",
]


def prepare_snapshot(
    project: ProjectRoot,
    binary: Path,
    _scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]] | None = None,
    *,
    observed: bool,
    code_cache: Path | None = None,
    system: bool = False,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
    collect_compiler_facts: bool = False,
) -> tuple[Path, SnapshotIdentity]:
    """Publish or reuse a Rust Base (and optional Code) snapshot via `current_store`."""
    store = current_store(
        project,
        binary,
        discovery=observed,
        system=system,
        code_layer=code_cache is not None,
        cache=code_cache,
        cached=False,
        lease=lease,
        startup=startup,
        collect_compiler_facts=collect_compiler_facts,
        verify_revision=not observed and code_cache is None,
    )
    if code_cache is not None and store.code_path is not None:
        return store.code_path, store.identity()
    return store.base_path, store.identity()


def prepare_target(
    root: Path, lease: ExitStack, binary: Path | None = None
) -> tuple[Path, SnapshotIdentity]:
    """Read declared intent and publish a Rust Base Target snapshot without collecting source."""
    core = binary or locate_core()
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "contract_v2",
        "root": str(root.resolve()),
        "config": "archkeel.toml",
    }
    base_path, _, identity = publish_rust_store(root.resolve(), core, request, lease=lease)
    return base_path, identity
