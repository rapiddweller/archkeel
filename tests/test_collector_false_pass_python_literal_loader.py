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
        "import importlib\nimportlib.import_module(name=f'app')\n",
    ],
    ids=["keyword", "constant-f-string", "keyword-f-string"],
)
def test_written_literal_loader_target_fails(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    compile(source, "client.py", "exec")
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root)
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"


@pytest.mark.parametrize(
    "source",
    [
        "import importlib\nx = 'x'\nimportlib.import_module(f'app{x}')\n",
        "import importlib\nname = 'app'\nimportlib.import_module(name=name)\n",
        "import importlib\nkwargs = {'name': 'app'}\nimportlib.import_module(**kwargs)\n",
        "import importlib\nargs = ('app',)\nimportlib.import_module(*args)\n",
        "import importlib\nimportlib.import_module('a' + 'pp')\n",
        "import importlib\nname = 'app'\nimportlib.import_module(name)\n",
    ],
)
def test_computed_loader_target_stays_a_window(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    compile(source, "client.py", "exec")
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root)
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
