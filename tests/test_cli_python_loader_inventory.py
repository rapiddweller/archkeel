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
        (
            "import importlib as loader\nfrom builtins import setattr as put\n"
            "put(loader, 'import_module', other)\n",
            3,
        ),
        ("import importlib\nimportlib.import_module = other\n", 2),
        ("import importlib\nsetattr(importlib, 'import_module', f)\n", 2),
        ("import sys\nsys.modules['importlib'] = x\n", 2),
        ("import builtins\nbuiltins.__import__ = f\n", 2),
        (
            "import importlib\nfrom builtins import delattr as remove\n"
            "remove(importlib, 'import_module')\n",
            3,
        ),
        (
            "import importlib\nfrom builtins import setattr as put\napply = put\n"
            "apply(importlib, 'import_module', other)\n",
            4,
        ),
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
        window["file"] == "src/app/writer/__init__.py"
        and window["line"] == line
        and window["cause"]
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )


def test_lexically_shadowed_loader_is_not_a_fixed_load(release_core: Path, tmp_path: Path) -> None:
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
            window["file"] == "src/app/client/__init__.py"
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
        window["file"] == "src/app/client/__init__.py"
        and "loader identity ambiguous" in window["cause"]
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )


@pytest.mark.parametrize(
    "header",
    [
        "def fake(name):\n    return 17\ndef f(x=(__import__ := fake)):\n    pass",
        "def f(x=(__import__ := fake)):\n    pass",
        "def f(*, x=(__import__ := fake)):\n    pass",
        "def f(x: (__import__ := fake)):\n    pass",
        "def f(*, x: (__import__ := fake)):\n    pass",
        "def f() -> (__import__ := fake):\n    pass",
        "@(__import__ := fake)\ndef f():\n    pass",
        "@(__import__ := fake)\nclass C:\n    pass",
        "class C((__import__ := fake)):\n    pass",
        "class C(metaclass=(__import__ := fake)):\n    pass",
        "f = lambda x=(__import__ := fake): x",
        "def f(x=[(__import__ := fake) for item in [1]]):\n    pass",
        "values = [(__import__ := fake) for x in [1]]",
        "values = [(lambda x=(__import__ := fake): x) for x in [1]]",
    ],
)
def test_header_binding_keeps_loader_call_a_window(
    release_core: Path, tmp_path: Path, header: str
) -> None:
    source = (
        "class Fake:\n    def __init__(self, *args, **kwargs):\n        pass\n"
        "fake = Fake\n" + header + "\n__import__('app')\n"
    )
    code = compile(source, "client.py", "exec")
    exec(code, {})
    result = verdict(
        release_core,
        project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[]),
    )
    assert rows(result)["FIXED-RUNTIME-LOAD"] != "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    call_line = len(source.splitlines())
    assert any(
        window["file"] == "src/app/client/__init__.py" and window["line"] == call_line
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )


def test_lambda_body_binding_does_not_shadow_enclosing_loader(
    release_core: Path, tmp_path: Path
) -> None:
    source = "fake = 1\nf = lambda: (__import__ := fake)\n__import__('app')\n"
    compile(source, "client.py", "exec")
    result = verdict(
        release_core,
        project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[]),
    )
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"


def test_header_without_binding_keeps_the_fixed_loader(release_core: Path, tmp_path: Path) -> None:
    source = "def f(x=1):\n    pass\n__import__('app')\n"
    result = verdict(
        release_core,
        project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[]),
    )
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "FAIL"


def test_nested_header_binding_keeps_a_window_at_the_call(
    release_core: Path, tmp_path: Path
) -> None:
    source = (
        "def fake(name):\n    return 17\n"
        "def outer():\n"
        "    def f(x=(__import__ := fake)):\n        pass\n"
        "    return __import__('app')\n"
        "outer()\n"
    )
    code = compile(source, "client.py", "exec")
    exec(code, {})
    result = verdict(
        release_core,
        project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[]),
    )
    assert rows(result)["FIXED-RUNTIME-LOAD"] != "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert any(
        window["file"] == "src/app/client/__init__.py" and window["line"] == 6
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    )
