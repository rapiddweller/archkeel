# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The parts of a system, read from the contract tree (AD-522, AD-3405).

A part is a directory that holds an `archkeel.toml` and a contract node `.archkeel.json`; the root
directory is no part. The id and the title of a part are the id of its node. The language and the
roots of a part come from its configuration, so nothing names a language. The core runs the tree in
one system run (`archkeel validate --system`). The gallery and the release gate take the parts
from here.
"""

from __future__ import annotations

import json
import re
import subprocess
import tomllib
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NODE = ".archkeel.json"
CONFIG = "archkeel.toml"
MAX_PARTS = 64
ID = re.compile(r"[a-z][a-z0-9-]{0,30}")


def part_nodes(root: Path) -> dict[str, str]:
    """The id of the node of each part, by the path of its configuration, sorted by path.

    The tracked files are the truth of a clean checkout; a folder without Git is walked.
    """
    tracked = subprocess.run(
        ["git", "ls-files", "-z", "--", f"*{CONFIG}"],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if tracked.returncode == 0:
        names = [name for name in tracked.stdout.split("\0") if name]
    else:
        names = [str(path.relative_to(root)) for path in root.rglob(CONFIG)]
    found: dict[str, str] = {}
    for name in sorted(names):
        directory = Path(name).parent
        node = root / directory / NODE
        if Path(name).name == CONFIG and directory != Path() and node.is_file():
            identifier = json.loads(node.read_text()).get("id")
            if not isinstance(identifier, str):
                raise ValueError(f"the node {directory / NODE} needs a text for `id`")
            found[name] = identifier
    return found


@dataclass(frozen=True)
class SystemPart:
    id: str  # the stable file name in the gallery: self/<id>.html
    title: str  # the name of the part
    config: str  # the scan configuration of the part, relative to the repository root
    language: str  # from the configuration: scan.language, upper case
    subject: str  # the title and the scan roots of the configuration

    @property
    def label(self) -> str:
        return f"{self.id} self-check"


@dataclass(frozen=True)
class System:
    title: str
    parts: tuple[SystemPart, ...]

    @property
    def name(self) -> str:
        """The title and the parts, for a heading: `ArchKeel (Python shell + Rust core)`."""
        return f"{self.title} ({' + '.join(part.title for part in self.parts)})"


def _scan(config: str, root: Path) -> tuple[str, list[str]]:
    try:
        table = tomllib.loads((root / config).read_text()).get("scan", {})
    except (OSError, ValueError):
        return "", []
    roots = table.get("roots", [])
    return str(table.get("language", "python")), [r for r in roots if isinstance(r, str)]


def load(root: Path = ROOT) -> System:
    """The system of a contract tree. A tree with no part, a repeated id or a bad id is refused."""
    node = root / NODE
    title = json.loads(node.read_text()).get("id") if node.is_file() else None
    if not isinstance(title, str) or not title:
        raise ValueError(f"the root node {NODE} needs a text for `id`")
    configs = part_nodes(root)
    if not 0 < len(configs) <= MAX_PARTS:
        raise ValueError(f"the contract tree needs 1 to {MAX_PARTS} parts")
    parts: list[SystemPart] = []
    for config, identifier in configs.items():
        if not ID.fullmatch(identifier) or any(part.id == identifier for part in parts):
            raise ValueError(f"the part id `{identifier}` is not valid or is repeated")
        language, roots = _scan(config, root)
        subject = f"{identifier} ({', '.join(roots)})" if roots else identifier
        parts.append(SystemPart(identifier, identifier, config, language.upper(), subject))
    return System(title, tuple(parts))
