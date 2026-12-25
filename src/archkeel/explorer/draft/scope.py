# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Divide the source files into those that the verdict of the draft reads and the rest.

The draft makes the project root the contract. The Core then reads the root project only, without
its test code. A plan that proposes other folders names components that no verdict covers.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Iterable, Sequence
from enum import StrEnum
from pathlib import Path, PurePosixPath

from ...git.repository import tracked_and_unignored
from ..records.rows import MeasuredModule
from ..records.source_paths import is_source, is_test_source

#: The Discovery id of the project whose manifest lies in the project root.
_ROOT_PROJECT = "."


class LeftOut(StrEnum):
    """Why the verdict does not read a file. The user sees this text."""

    OWN_PROJECT = "a project of its own; the scan of the root project does not read it"
    TEST = "test code; the verdict reads production code only"
    UNREAD = "the scan does not read these files"


def verdict_modules(modules: Sequence[MeasuredModule]) -> list[MeasuredModule]:
    """The measured modules that the verdict reads.

    Without a project in the root, the Core reads each project as a part of its own.
    """
    alone = any(module.part == _ROOT_PROJECT for module in modules)
    return [
        module
        for module in modules
        if not module.is_test and not (alone and module.part != _ROOT_PROJECT)
    ]


def left_out(
    root: Path, modules: Sequence[MeasuredModule], read: Sequence[MeasuredModule]
) -> list[tuple[str, int, LeftOut]]:
    """The folders with source files that the verdict does not read: folder, files and reason."""
    kept = {module.path for module in read}
    measured = {module.path for module in modules if not module.is_test}
    listed = {
        path.as_posix()
        for path in tracked_and_unignored(root)
        if is_source(PurePosixPath(path)) and (root / path).is_file()
    }
    open_folders = {str(folder) for path in kept for folder in PurePosixPath(path).parents}
    found: Counter[tuple[str, LeftOut]] = Counter()
    for path in listed - kept:
        reason = (
            LeftOut.OWN_PROJECT
            if path in measured
            else LeftOut.TEST
            if is_test_source(PurePosixPath(path))
            else LeftOut.UNREAD
        )
        found[_folder(PurePosixPath(path).parent, open_folders), reason] += 1
    return [(folder, count, reason) for (folder, reason), count in sorted(found.items())]


def _folder(own: PurePosixPath, open_folders: Iterable[str]) -> str:
    """The highest folder with no file that the verdict reads, or the folder of the file itself."""
    above = [str(own), *map(str, own.parents)]
    return next((name for name in reversed(above) if name not in open_folders), above[0])
