# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""D4 keeps loader writes as windows beside the written call."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, project, rows, verdict


@pytest.mark.parametrize(
    ("writer", "line"),
    [
        ("import importlib as loader\nfrom builtins import setattr as put\nput(loader, 'import_module', other)\n", 3),
        ("import importlib\nimportlib.import_module = other\n", 2),
        ("import importlib\nsetattr(importlib, 'import_module', f)\n", 2),
        ("import sys\nsys.modules['importlib'] = x\n", 2),
        ("import builtins\nbuiltins.__import__ = f\n", 2),
        ("import importlib\nfrom builtins import delattr as remove\nremove(importlib, 'import_module')\n", 3),
        ("import importlib\nfrom builtins import setattr as put\napply = put\napply(importlib, 'import_module', other)\n", 4),
        ("import importlib\nmodule = importlib\nmodule.import_module = other\n", 3),
        ("import importlib\nimportlib.__setattr__('import_module', other)\n", 2),
        ("import importlib\nobject.__setattr__(importlib, 'import_module', other)\n", 2),
        ("import importlib\nimportlib.__dict__['import_module'] = other\n", 2),
        ("import importlib\nvars(importlib)['import_module'] = other\n", 2),
        ("import importlib\ndel importlib.import_module\n", 2),
    ],
)
def test_loader_write_stays_in_inventory(
    release_core: Path, tmp_path: Path, writer: str, line: int
) -> None:
    files = {
        **BASE,
        "src/app/client.py": "import importlib\nimportlib.import_module('app.service')\n",
        "src/app/writer.py": writer,
    }
    result = verdict(release_core, project(tmp_path, files, contract_rules=[]))
    assert result["status"] == "FAIL"
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert any(
        window["file"] == "src/app/writer.py"
        and window["line"] == line
        and window["cause"]
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )


def test_lexically_shadowed_loader_is_not_a_fixed_load(
    release_core: Path, tmp_path: Path
) -> None:
    source = "import importlib\ndef load(importlib):\n    importlib.import_module('app.service')\n"
    result = verdict(
        release_core,
        project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[]),
    )
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "PASS"


@pytest.mark.parametrize(
    ("source", "shadow", "fixed"),
    [
        ("import importlib\nimportlib.import_module('app.service')\n", "importlib", False),
        (
            "from importlib import import_module as load\nload('app.service')\n",
            "importlib",
            False,
        ),
        ("import builtins\nbuiltins.__import__('app.service')\n", "builtins", False),
        ("__import__('app.service')\n", "builtins", False),
        ("import importlib\nimportlib.import_module('app.service')\n", "importlib_extra", True),
        (
            "from importlib import import_module as load\nload('app.service')\n",
            "importlib_extra",
            True,
        ),
    ],
)
def test_scanned_root_shadow_keeps_loader_identity_open(
    release_core: Path, tmp_path: Path, source: str, shadow: str, fixed: bool
) -> None:
    files = {
        **BASE,
        "src/app/client.py": source,
        f"src/{shadow}.py": "def import_module(name):\n    return None\n",
    }
    result = verdict(release_core, project(tmp_path, files, contract_rules=[]))
    if fixed:
        assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"
    else:
        assert rows(result)["FIXED-RUNTIME-LOAD"] != "FAIL"
        assert any(
            window["file"] == "src/app/client.py"
            and "loader identity ambiguous" in window["cause"]
            for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
        )


def test_unreadable_root_shadow_still_keeps_loader_identity_open(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "src/app/client.py": "import importlib\nimportlib.import_module('app.service')\n",
        "src/importlib.py": "def broken(:\n",
    }
    result = verdict(release_core, project(tmp_path, files, contract_rules=[]))
    assert rows(result)["FIXED-RUNTIME-LOAD"] != "FAIL"
    assert any(
        window["file"] == "src/app/client.py" and "loader identity ambiguous" in window["cause"]
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )
