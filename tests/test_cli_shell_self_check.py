# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-478: the core decides each shell rule of the root contract over the Python part (#880).

The test copies `src/archkeel`, its node and the root node into a Git repository and runs
`archkeel validate --system` with the core of this build. Planted imports show that a shell rule
can fail. No status or gap count is pinned.
"""

from __future__ import annotations

import shutil
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from core_support import ROOT, SUFFIX, copy_cited, run
from corpus_support import commit_tree

from archkeel.cli import core_only

sys.path.insert(0, str(ROOT / "tools"))

CONFIG = "src/archkeel/archkeel.toml"
NODES = (".archkeel.json", "src/archkeel/.archkeel.json", CONFIG, "pyproject.toml")


@pytest.fixture
def shell_tree(tmp_path: Path) -> Iterator[Path]:
    """A Git repository with the shell source and the nodes, as they are in this checkout."""
    root = tmp_path / "shell"
    shutil.copytree(
        ROOT / "src/archkeel",
        root / "src/archkeel",
        ignore=shutil.ignore_patterns("__pycache__", "*.pyc"),
    )
    for name in NODES:
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, root / name)
    # Include the remaining contract nodes so root rules scoped to named native/studio
    # components (e.g. LAYERS) resolve cleanly without copying non-shell scan configs.
    for folder in ("src/engine", "src/studio"):
        for node in (ROOT / folder).rglob(".archkeel.json"):
            rel = node.relative_to(ROOT)
            if "target" in rel.parts or "node_modules" in rel.parts:
                continue
            (root / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(node, root / rel)
    copy_cited(root, ROOT, ".archkeel.json")
    yield root


def decide(root: Path, built: Path) -> tuple[int, dict[str, Any]]:
    commit_tree(root)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: built / f"archkeel-core{SUFFIX}")
        return run("validate", "--system", "--root", str(root), "--config", CONFIG)


def test_a_planted_import_fails_the_rule_that_names_it(shell_tree: Path, built: Path) -> None:
    plants = {
        "exchange/core_binary.py": "from .core_frame import Status\n",
        "exchange/core_json.py": "import subprocess\n",
        "cli/core_output.py": "import requests\n",
        "exchange/core_frame.py": "from archkeel.cli.core_only import run\n",
    }
    for name, line in plants.items():
        path = shell_tree / "src/archkeel" / name
        path.write_text(path.read_text() + line)
    code, result = decide(shell_tree, built)
    failing = {rule for rule, row in result["frame"]["rules"].items() if row[1] == "FAIL"}
    assert {
        "SHELL-ONLY-LAUNCH-STARTS-A-PROCESS",
        "SHELL-EXTERNAL-COMPLETE",
    } <= failing
    assert (code, result["status"]) == (1, "FAIL")
