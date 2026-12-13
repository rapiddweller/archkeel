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
        "__import__(name='app')\n",
        "__import__(name=f'app', globals={}, locals=None, fromlist=(), level=0)\n",
        "__import__('app', {}, None, [], level=0)\n",
        "import importlib\nimportlib.import_module(name='.client', package='app')\n",
        "import importlib\nimportlib.import_module(package='app', name='.client')\n",
        "import importlib\nimportlib.import_module('.client', package='app')\n",
        "import importlib\nimportlib.import_module('.client', 'app')\n",
        "import importlib\nimportlib.import_module(name=f'.client', package=f'app')\n",
        "import importlib\nimportlib.import_module('app', package='app')\n",
        "import importlib\nimportlib.import_module(name='app', package=None)\n",
        "import importlib\nimportlib.import_module('os', package=1)\n",
        "import importlib\nimportlib.import_module('os', package=None)\n",
        "import importlib\npackage = 1\nimportlib.import_module('os', package=package)\n",
    ],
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
        "import importlib\npackage = 'app'\n"
        "importlib.import_module(name='.client', package=package)\n",
        "level = 0\n__import__(name='app', level=level)\n",
        "__import__('app', name='app')\n",
        "import importlib\nimportlib.import_module('app', name='app')\n",
        "__import__(name='app', fromlist=['client'])\n",
        "__import__(name='app', level=1)\n",
        "g = {}\n__import__(name='app', globals=g)\n",
        "import importlib\nimportlib.import_module('.x', package=1)\n",
        "import importlib\nimportlib.import_module('.x')\n",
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
