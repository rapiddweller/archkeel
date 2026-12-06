# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the layout input and label geometry of the Studio UML board from its TypeScript source."""

from pathlib import Path

import pytest
from ts_runner import TS_TESTS, run_ts_tests, toolchain_missing


@pytest.mark.parametrize(
    "name",
    ["design_uml_layout", "design_uml_labels", "design_uml_interface"],
)
@pytest.mark.skipif(toolchain_missing() is not None, reason=toolchain_missing() or "")
def test_uml_board_source(name: str, tmp_path: Path) -> None:
    result = run_ts_tests(TS_TESTS / f"{name}.test.ts", tmp_path)
    assert result.returncode == 0, result.stdout + result.stderr
