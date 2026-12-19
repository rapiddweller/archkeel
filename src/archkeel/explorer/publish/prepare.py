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
    StoreState,
    TargetRefused,
    check_store_identity,
    current_store,
    publish_rust_store,
)

__all__ = [
    "CurrentStore",
    "StoreState",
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
) -> tuple[Path, SnapshotIdentity]:
    """Publish a Rust Base (and optional Code) snapshot and return `(base_path, identity)`."""
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "discovery" if observed else "verification",
        "root": str(project.path.resolve()),
        "config": project.config,
        "discover_root": project.discover,
        "explorer": True,
        "topology": True,
        "code_index": code_cache is not None,
    }
    if system:
        request["system"] = True
    if not (project.path / project.config).exists():
        request["config_optional"] = True
    base_path, code_path, identity = publish_rust_store(
        project.path, binary, request, cache=code_cache, lease=lease, startup=startup
    )
    if code_cache is not None and code_path is not None:
        return code_path, identity
    return base_path, identity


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
