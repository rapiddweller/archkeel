# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The layout areas of a repository and the exclusive file writer of `init`.

`init` reads the folder layout and the manifests only: no source, no import, no fact. The
Core's one writer (`init_contract`, `add_component`) writes the contract, not this module.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Final

from .init_areas import (
    DOCUMENT,
    Area,
    Layout,
    NothingToDraft,
    _dart_layout,
    _folders,
    _python_layouts,
    _python_one_script,
    _rust_layout,
)
from .init_typescript import _typescript_layout, _typescript_project

__all__ = ["CONFIG", "DOCUMENT", "SYSTEM", "File", "NothingToDraft", "write_missing"]


def _workspaces(folder: Path) -> bool:
    try:
        data = json.loads((folder / "package.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return isinstance(data, dict) and bool(data.get("workspaces"))


def _layout_of(repo: Path, folder: Path) -> Layout | None:
    """The layout of a Cargo, package.json or pubspec manifest in `folder`, or `None`."""
    if (folder / "Cargo.toml").is_file() and (layout := _rust_layout(repo, folder)):
        return layout
    if (folder / "package.json").is_file():
        # One scan of all workspace members needs one tsconfig that covers them. Without a root
        # tsconfig.json each member with its own is a project of its own, found below.
        if _workspaces(folder) and (folder / "tsconfig.json").is_file():
            return _typescript_layout(repo, folder)
        if (folder / "tsconfig.json").is_file():
            return _typescript_project(repo, folder)
    if (folder / "pubspec.yaml").is_file():
        return _dart_layout(repo, folder)
    return None


def _discover(repo: Path) -> tuple[list[Area], str]:
    """The areas of `repo`, and the first reason that a folder gave none (for a refusal)."""
    areas: list[Area] = []
    claimed: list[Path] = []
    why = ""
    for folder in _folders(repo):
        if any(folder.is_relative_to(done) for done in claimed):
            continue
        relative = folder.relative_to(repo).as_posix() or "."
        try:
            layout = _layout_of(repo, folder)
            if layout is not None:
                areas.append(Area(relative, layout))
                # The members of a workspace are inside it; a project owns its folder.
                members = [repo / root for root in layout.roots] if _workspaces(folder) else []
                claimed += members or ([folder] if folder != repo else [])
        except NothingToDraft as error:
            why = why or str(error)
        # A Python project can share its folder with a Cargo or Node manifest.
        if folder == repo or any((folder / n).is_file() for n in ("pyproject.toml", "setup.py")):
            try:
                areas += [Area(layout.roots[0], layout) for layout in _python_layouts(repo, folder)]
            except NothingToDraft as error:
                why = why or str(error)
    return areas, why


def _detect(repo: Path, *, observed: bool) -> list[Area]:
    """The areas of the repository, or `NothingToDraft` when it has none."""
    areas, why = _discover(repo)
    if not areas and observed and (layout := _python_one_script(repo)):
        return [Area(".", layout)]
    if not areas:
        raise NothingToDraft(
            why
            or "no Python package, Cargo workspace, TypeScript project or Dart package found "
            "(folder layout and manifest only)."
        )
    return areas


CONFIG: Final = "archkeel.toml"
# The old system run still reads this path (core_only.py); it goes with the system run.
SYSTEM: Final = "docs/architecture/architecture-system.json"


@dataclass(frozen=True)
class File:
    """One file to create. It is never replaced."""

    path: str
    text: str


def write_missing(root: Path, files: tuple[File, ...]) -> list[str]:
    """Create each file that does not exist, exclusively, and return the names.

    A file that appears meanwhile is never replaced. A failure removes what this call wrote, then
    raises `OSError`.
    """
    written: list[Path] = []
    try:
        for item in files:
            target = root / item.path
            if target.exists():
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("x", encoding="utf-8") as handle:
                written.append(target)
                handle.write(item.text)
    except OSError:
        for target in written:
            target.unlink(missing_ok=True)
        raise
    return [path.relative_to(root).as_posix() for path in written]
