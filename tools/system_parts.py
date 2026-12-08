# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The parts of a system: the directories of the contract tree with an `archkeel.toml` (AD-3405).

A part is a directory that holds an `archkeel.toml` and a contract node `.archkeel.json`; the root
directory is no part. The id of a part is the id of its node. The core runs the tree in one system
run (`archkeel validate --system`). The release gate and the self-scan cache read the parts here.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NODE = ".archkeel.json"
CONFIG = "archkeel.toml"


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
