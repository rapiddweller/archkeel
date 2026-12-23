# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the test-inclusive code index for impact analysis."""

import shutil
import stat
from contextlib import ExitStack
from pathlib import Path

from ...exchange.core_binding import ProjectRoot
from ..publish.current_store import CodeIdentity, current_store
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


def prepare_base_store(
    project: ProjectRoot, binary: Path, lease: ExitStack, *, system: bool = False
) -> Path:
    """Publish only the Base store. It answers first while the Code index builds."""
    return current_store(
        project,
        binary,
        discovery=not system,
        system=system,
        cached=True,
        lease=lease,
    ).base_path


def prepare_code_index(
    project: ProjectRoot,
    binary: Path,
    lease: ExitStack,
    *,
    cache: Path | None,
    system: bool = False,
    cached: bool = False,
) -> tuple[Path, Path, CodeIdentity]:
    """Collect and publish the Rust Base + Code store via `shell-publish`."""
    store = current_store(
        project,
        binary,
        discovery=not system,
        system=system,
        code_layer=True,
        cache=cache,
        cached=cached,
        lease=lease,
    )
    if store.code_path is None or store.code_key is None:
        raise ValueError("Rust Code store was not created for the code index")
    identity = CodeIdentity(store.identity(), store.code_key, code_fresh=True)
    return store.base_path, store.code_path, identity
