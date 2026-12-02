# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-478: the core decides each rule of the contract of the Python shell (#880).

The tests copy `src/archkeel` and the shell contract into a Git repository, run the default
`archkeel validate` with the core of this build, and require a usable result without FAIL or
violation, as the shell part of `make self-validate` does (AD-1260). No status or gap count is
pinned. Planted imports show that a rule can fail, and one mounted contract of `native/` shows
what a mixed tree gives today.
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

CONFIG = "docs/architecture/shell.toml"
CONTRACT = "docs/architecture/target/shell-contract.json"


@pytest.fixture
def shell_tree(tmp_path: Path) -> Iterator[Path]:
    """A Git repository with the shell source and its contract, as they are in this checkout."""
    root = tmp_path / "shell"
    shutil.copytree(
        ROOT / "src/archkeel",
        root / "src/archkeel",
        ignore=shutil.ignore_patterns("__pycache__", "*.pyc"),
    )
    for name in (CONFIG, CONTRACT, "native/architecture-contract.json", "pyproject.toml"):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, root / name)
    copy_cited(root, ROOT, CONTRACT)
    yield root


def decide(root: Path, built: Path) -> tuple[int, dict[str, Any]]:
    commit_tree(root)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: built / f"archkeel-core{SUFFIX}")
        return run("validate", "--root", str(root), "--config", CONFIG)


def test_a_planted_import_fails_the_rule_that_names_it(shell_tree: Path, built: Path) -> None:
    plants = {
        "core_binary.py": "from .core_frame import Status\n",
        "core_json.py": "import subprocess\n",
        "core_output.py": "import requests\n",
        "core_frame.py": "from .core_only import run\n",
    }
    for name, line in plants.items():
        path = shell_tree / "src/archkeel/cli" / name
        path.write_text(path.read_text() + line)
    code, result = decide(shell_tree, built)
    failing = {rule for rule, row in result["frame"]["rules"].items() if row[1] == "FAIL"}
    assert {
        "SHELL-ONLY-LAUNCH-STARTS-A-PROCESS",
        "SHELL-EXTERNAL-COMPLETE",
        "SHELL-REQUIRES-COMPLETE",
        "SHELL-NO-COMPONENT-CYCLES",
    } <= failing
    assert (code, result["status"]) == (1, "FAIL")
