# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Identify TypeScript areas for init without selecting compiler inputs."""

import json
from pathlib import Path

from .init_areas import Layout, _members, _name, _refuse

_TYPESCRIPT = "typescript"


def _typescript_layout(repo: Path, root: Path) -> Layout:
    """Only workspace members claim nested project directories during area discovery."""
    try:
        data = json.loads((root / "package.json").read_text(encoding="utf-8"))
    except ValueError as error:
        raise _refuse(f"package.json is not valid JSON ({error})") from None
    spaces = data.get("workspaces") if isinstance(data, dict) else None
    if isinstance(spaces, dict):
        spaces = spaces.get("packages")
    members: list[Path] = []
    if isinstance(spaces, list) and spaces:
        members = _members(root, [s for s in spaces if isinstance(s, str)], "package.json")
        if len(members) < 2:
            raise _refuse("package.json workspaces name fewer than two packages")
    roots = tuple(member.relative_to(repo).as_posix() for member in members)
    return Layout(_TYPESCRIPT, _name(repo.name), roots, ())
