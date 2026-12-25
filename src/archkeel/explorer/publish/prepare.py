# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish immutable Rust Base (and optional Code) snapshots via `archkeel-core scan --store`."""

from __future__ import annotations

from contextlib import ExitStack
from pathlib import Path

from ...exchange.core_binary import locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_json import CoreError, NoSingleProject
from ...exchange.native_scan import SCAN_PROTOCOL
from ...exchange.scan import ScanOptions, use_discovery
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
    "prepare_live",
    "prepare_target",
]


def _prepare_snapshot(
    project: ProjectRoot,
    binary: Path,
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
        lease=lease,
        startup=startup,
        collect_compiler_facts=collect_compiler_facts,
        verify_revision=not observed and code_cache is None,
    )
    if code_cache is not None and store.code_path is not None:
        return store.code_path, store.identity()
    return store.base_path, store.identity()


_REQUESTED = (
    "Discovery was requested, so this session gives no verdict. "
    "Start again without --discovery to verify the contract."
)
_NO_CONTRACT = (
    "No contract exists, so there is no verdict. "
    "Draft a contract or write .archkeel.json, then rescan."
)
_NO_PROJECT = (
    "The contract cannot be verified as one project, so this scan is a Discovery: {error}. "
    "Declare scan in .archkeel.json and rescan, or start again with --system."
)
_REFUSED = (
    "The last scan of the contract was refused, so there is no verdict: {error}. "
    "Correct the cause, then rescan."
)


def prepare_live(
    project: ProjectRoot,
    binary: Path,
    options: ScanOptions,
    reasons: dict[Path, str],
    *,
    lease: ExitStack,
    startup: SnapshotSession | None = None,
    collect_compiler_facts: bool = False,
) -> tuple[Path, SnapshotIdentity]:
    """Choose the mode of this scan, publish it and keep in `reasons` why it has no verdict.

    Only the refusal "no single project" opens Discovery beside a contract (AD-3997). Each other
    refusal, such as a broken contract, reaches the caller. It also replaces the reasons of the
    snapshots that stay open: "No contract exists" is no longer true for them."""

    def publish(observed: bool, collect: bool) -> tuple[Path, SnapshotIdentity]:
        return _prepare_snapshot(
            project,
            binary,
            observed=observed,
            system=options.system,
            lease=lease,
            startup=startup,
            collect_compiler_facts=collect,
        )

    discovery = use_discovery(project, options)
    reason = (_REQUESTED if options.discovery else _NO_CONTRACT) if discovery else None
    try:
        path, identity = publish(discovery, collect_compiler_facts)
    except NoSingleProject as error:
        if discovery or options.system or collect_compiler_facts:
            raise
        path, identity = publish(True, False)
        reason = _NO_PROJECT.format(error=error)
    except (CoreError, OSError, ValueError) as error:
        if not discovery:
            reasons.update(dict.fromkeys(reasons, _REFUSED.format(error=str(error).rstrip("."))))
        raise
    if reason is None:
        reasons.pop(path, None)
    else:
        reasons[path] = reason
    return path, identity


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
