# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the test-inclusive code index for impact analysis."""

import shutil
import stat
from collections.abc import Mapping
from contextlib import ExitStack
from pathlib import Path

from ...exchange.core_arguments import Options
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_explorer_identity import (
    CARGO_LOCK,
    CARGO_MANIFEST,
    build_allowed,
    current_identity,
)
from ...exchange.core_frame import CoreFrame
from ...exchange.scan import explorer_scan
from ..publish.prepare import prepare_snapshot
from ..snapshot.store import SnapshotIdentity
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


def prepare_code_index(
    project: ProjectRoot, binary: Path, lease: ExitStack, *, cache: Path, system: bool = False
) -> tuple[Path, SnapshotIdentity]:
    """Collect and publish the source index using the Explorer snapshot lifecycle."""
    options = Options(
        config_given=(project.path / project.config).is_file(),
        discovery=True,
        system=system,
    )

    def scan(target: ProjectRoot) -> tuple[bytes, CoreFrame | Mapping[str, object]]:
        return explorer_scan(options, target, binary, code_index=True)

    path, built = prepare_snapshot(
        project, binary, scan, observed=True, system=system, lease=lease, code_cache=cache
    )
    if current_identity(project, binary, discovery=True, system=system) != built:
        raise ValueError("sources changed while preparing the code index")
    return path, built
