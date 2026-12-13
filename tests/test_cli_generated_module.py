# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A missing import stays a gap without shell observations."""

from pathlib import Path

from test_cli_core_only_scan import command
from test_cli_python_target import target_project


def test_a_git_ignored_missing_module_stays_a_gap(release_core: Path, tmp_path: Path) -> None:
    root = target_project(tmp_path)
    (root / "src/app/client/__init__.py").write_text("from app.gen import Thing\n")
    (root / ".gitignore").write_text("# generated\nsrc/app/gen.py\n")
    done = command(release_core, root, "--text")
    assert done.returncode == 3, done.stdout
    assert "1 x an imported module that has no file in the scan" in done.stdout
    assert "src/app/client/__init__.py:1:0: app.gen" in done.stdout
    assert "ignore rule" not in done.stdout
    assert "Fix: generate or build the module before the scan" in done.stdout
    assert "project_module_not_found" not in done.stdout
    # The gap stays a gap: the verdict is not PASS, and the JSON keeps the machine reason.
    assert "project_module_not_found: app.gen" in command(release_core, root, "--json").stdout


def test_a_missing_module_without_an_ignore_rule_does_not_claim_one(
    release_core: Path, tmp_path: Path
) -> None:
    root = target_project(tmp_path)
    (root / "src/app/client/__init__.py").write_text("from app.gen import Thing\n")
    done = command(release_core, root, "--text")
    assert done.returncode == 3, done.stdout
    assert "app.gen" in done.stdout
    assert "ignore rule" not in done.stdout
    # Three rules pass at their doors; the open gap keeps the run UNKNOWN, never PASS.
    assert done.stdout.startswith("validate: UNKNOWN -> exit 3 (PASS 3 ")
    assert "coverage gaps: 1" in done.stdout
