# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Python target selection reaches the collector, the verdict and the text summary."""

import json
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_native_python_imports import BASE, RULE, project


def target_project(root: Path) -> Path:
    """A project with no unresolved component-dependency decisions."""
    return project(
        root,
        BASE,
        contract_rules=[{**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"}],
    )


def test_python_target_is_selected_from_the_project_requirement(
    release_core: Path, tmp_path: Path
) -> None:
    """A Python 3.13 project must not be checked against the collector's 3.14 default."""
    root = target_project(tmp_path)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.13,<3.14"\n')
    done = command(release_core, root, "--text")
    assert done.returncode == 0, done.stdout
    assert "Python 3.13" in done.stdout
    assert ">=3.13,<3.14" in done.stdout


def test_python_target_can_be_selected_and_an_unsupported_target_is_named(
    release_core: Path, tmp_path: Path
) -> None:
    """The configuration selects a supported target and names the supported range otherwise."""
    root = target_project(tmp_path)
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.13"\n')
    done = command(release_core, root, "--text")
    assert done.returncode == 0, done.stdout
    assert "Python 3.13" in done.stdout
    config.write_text(config.read_text().replace('python = "3.13"', 'python = "3.10"'))
    done = command(release_core, root, "--text")
    assert done.returncode == 2, done.stdout
    assert "3.10" in done.stdout and "3.11" in done.stdout and "3.14" in done.stdout
    assert "set python in [scan]" in done.stdout


def test_ruff_grammar_is_independent_of_the_project_target(
    release_core: Path, tmp_path: Path
) -> None:
    root = target_project(tmp_path)
    (root / "src/app/client/__init__.py").write_text("type Item = int\n")
    config = root / "archkeel.toml"
    original = config.read_text()
    config.write_text(original + 'python = "3.11"\n')
    before = command(release_core, root, "--json")
    assert json.loads(before.stdout)["status"] == "PASS", before.stdout
    config.write_text(original + 'python = "3.12"\n')
    after = command(release_core, root, "--json")
    assert json.loads(after.stdout)["status"] == "PASS", after.stdout


def test_python_target_mismatch_keeps_the_gap_and_names_both_versions(
    release_core: Path, tmp_path: Path
) -> None:
    """An explicitly selected target that the project excludes cannot produce PASS."""
    root = target_project(tmp_path)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.13,<3.14"\n')
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.12"\n')
    done = command(release_core, root, "--text")
    assert done.returncode == 3, done.stdout
    assert "Python 3.12" in done.stdout and ">=3.13,<3.14" in done.stdout


@pytest.mark.parametrize("metadata", [None, "[project]\n"])
def test_python_target_defaults_when_no_requirement_exists(
    release_core: Path, tmp_path: Path, metadata: str | None
) -> None:
    """An absent requirement uses the named default, not a fictional interpreter."""
    root = target_project(tmp_path / "project")
    if metadata is None:
        (root / "pyproject.toml").rename(tmp_path / "saved-pyproject.toml")
    else:
        (root / "pyproject.toml").write_text(metadata)
    done = command(release_core, root, "--text")
    assert done.returncode == 0, done.stdout
    assert "Python 3.14" in done.stdout and "collector default" in done.stdout


@pytest.mark.parametrize("requirement", ["''", '"invalid"'])
def test_a_configured_python_target_does_not_forgive_an_invalid_requirement(
    release_core: Path, tmp_path: Path, requirement: str
) -> None:
    root = target_project(tmp_path)
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.13"\n')
    (root / "pyproject.toml").write_text(f"[project]\nrequires-python = {requirement}\n")
    done = command(release_core, root, "--json")
    assert done.returncode == 3, done.stdout
    assert json.loads(done.stdout)["status"] == "UNKNOWN", done.stdout


def test_a_range_that_includes_a_supported_version_scans_without_a_python_key(
    release_core: Path, tmp_path: Path
) -> None:
    root = target_project(tmp_path)
    for requires in (">=3.10", ">=3.9"):
        (root / "pyproject.toml").write_text(f'[project]\nrequires-python = "{requires}"\n')
        done = command(release_core, root, "--text")
        assert done.returncode == 0, done.stdout
        assert "Python 3.11 standard library" in done.stdout
        assert "Ruff reads Python 3.15 syntax" in done.stdout


def test_a_range_entirely_below_3_11_keeps_the_refusal(release_core: Path, tmp_path: Path) -> None:
    root = target_project(tmp_path)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.9,<3.11"\n')
    done = command(release_core, root, "--text")
    assert done.returncode == 2, done.stdout
    assert 'requires-python ">=3.9,<3.11" is unsupported' in done.stdout


@pytest.mark.parametrize("requirement", ["<3.11", "==3.9.*", "<3.13"])
def test_unread_requirement_does_not_recommend_an_excluded_target(
    release_core: Path, tmp_path: Path, requirement: str
) -> None:
    root = target_project(tmp_path)
    (root / "pyproject.toml").write_text(f'[project]\nrequires-python = "{requirement}"\n')
    done = command(release_core, root, "--text")
    assert done.returncode == 2, done.stdout
    assert f'Cannot read requires-python "{requirement}"' in done.stdout
    assert "only if the project allows it" in done.stdout
