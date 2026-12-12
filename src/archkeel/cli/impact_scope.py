# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the test-inclusive code index for impact analysis."""

from collections.abc import Mapping
from contextlib import ExitStack
from pathlib import Path

from archkeel.explorer.snapshot.store import SnapshotIdentity

from .core_arguments import Options
from .core_binding import ProjectRoot
from .core_explorer import _prepare_snapshot
from .core_frame import CoreFrame
from .core_only import explorer_scan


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

    return _prepare_snapshot(
        project, binary, scan, observed=True, system=system, lease=lease, code_cache=cache
    )
