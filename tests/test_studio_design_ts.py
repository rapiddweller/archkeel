# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Every TypeScript test of the Studio under `tests/ts` runs under pytest, so a new file cannot be forgotten."""

from pathlib import Path

import pytest
from ts_runner import TS_TESTS, run_ts_tests, toolchain_missing

FILES = sorted(TS_TESTS.glob("*.test.ts"))


@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
@pytest.mark.usefixtures("studio_assets")
@pytest.mark.parametrize("test_file", FILES, ids=lambda path: path.stem)
def test_typescript_test_file(test_file: Path, tmp_path: Path) -> None:
    result = run_ts_tests(test_file, tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr


def test_the_glob_finds_the_known_files() -> None:
    # A rename or a move that hides a file from the glob fails here, not silently.
    assert {path.name for path in FILES} >= {
        "design_declared_v6.test.ts",
        "design_interface_projection.test.ts",
        "workspace_selection.test.ts",
    }
