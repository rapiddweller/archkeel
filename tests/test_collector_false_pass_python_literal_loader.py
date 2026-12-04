# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written literal loader targets must fail the fixed-load rule."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, project, rows, verdict


@pytest.mark.parametrize(
    "source",
    [
        "import importlib\nimportlib.import_module(name='app')\n",
        "import importlib\nimportlib.import_module(f'app')\n",
    ],
    ids=["keyword", "constant-f-string"],
)
@pytest.mark.xfail(strict=True, reason="The Python collector does not recognize these written targets.")
def test_written_literal_loader_target_fails(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    compile(source, "client.py", "exec")
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root)
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"
