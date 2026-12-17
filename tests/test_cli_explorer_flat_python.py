# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A repository of root-level Python scripts opens as observed source."""

from pathlib import Path

import pytest
from corpus_support import commit_tree
from discovery_support import discover

from archkeel.cli.init_draft import NothingToDraft, _detect
from archkeel.exchange.core_json import CoreRefused


def test_observed_flat_scripts_use_the_real_native_collector(tmp_path: Path, built: Path) -> None:
    (tmp_path / "main.py").write_text("def run():\n    return 1\n")
    (tmp_path / "test_helper.py").write_text("pass\n")
    commit_tree(tmp_path)
    with pytest.raises(NothingToDraft):
        _detect(tmp_path)
    before = {p.name for p in tmp_path.iterdir()}
    # Discovery drafts no configuration: the scan is named here, and the scan writes nothing else.
    document = discover(
        tmp_path,
        built / "archkeel-core",
        '[scan]\nlanguage = "python"\nnamespace = "main"\nroots = ["."]\n'
        "exclude_test_sources = true\n",
    )
    paths = {file["path"] for part in document["explorer"] for file in part["files"]}
    assert "main.py" in paths, document["collection_gaps"]
    assert "test_helper.py" not in paths
    assert {p.name for p in tmp_path.iterdir()} == before | {"archkeel.toml"}


def test_multiple_root_scripts_do_not_create_observed_parts(
    tmp_path: Path, release_core: Path
) -> None:
    (tmp_path / "main.py").write_text("pass\n")
    (tmp_path / "helper.py").write_text("pass\n")
    with pytest.raises(CoreRefused, match="no deterministic single-language project"):
        discover(tmp_path, release_core)


def test_nested_projects_keep_their_own_tests_in_the_code_index(
    tmp_path: Path, release_core: Path
) -> None:
    expected = {}
    for folder, name in ((".", "app"), ("tools/worker", "worker")):
        project = tmp_path / folder
        package = project / "src" / name
        package.mkdir(parents=True)
        (project / "pyproject.toml").write_text(f'[project]\nname="{name}"\n')
        (package / "__init__.py").write_text("value = 1\n")
        (project / "tests").mkdir()
        test = project / "tests" / f"test_{name}.py"
        test.write_text(f"import {name}\n")
        expected[folder] = {
            p.relative_to(tmp_path).as_posix() for p in (package / "__init__.py", test)
        }
    result = discover(tmp_path, release_core, code_index=True)
    assert {
        part["part"]: {file["path"] for file in part["files"]} for part in result["explorer"]
    } == expected
