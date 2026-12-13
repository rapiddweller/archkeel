# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A construct rule judges written syntax, not the contents of a runtime window."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, RULE, project, verdict


@pytest.mark.parametrize(
    ("source", "construct", "expected"),
    [
        ("compile('getattr(x, \"y\")', '<expr>', 'eval')\n", "getattr", "PASS"),
        ("import builtins\nx = 1\n", "dynamic_import", "PASS"),
        ("getattr(object(), 'x')\n", "getattr", "FAIL"),
        ("getattr(object(), '__dict__')\n", "dunder_dict", "FAIL"),
        ("table['__dict__']\n", "dunder_dict", "PASS"),
        ("import builtins as b\nb.getattr(object(), 'x')\n", "getattr", "FAIL"),
        ("from builtins import getattr as get\nget(object(), 'x')\n", "getattr", "FAIL"),
        (
            "def f():\n    from builtins import getattr as get\n    get(object(), 'x')\n",
            "getattr",
            "FAIL",
        ),
        (
            "def f():\n    from builtins import getattr as get\ndef g():\n    get(object(), 'x')\n",
            "getattr",
            "UNKNOWN",
        ),
        ("import builtins as b\nb.__import__('os')\n", "dynamic_import", "FAIL"),
        (
            "def f():\n    from importlib import import_module as load\n    load('os')\n",
            "dynamic_import",
            "FAIL",
        ),
        (
            "def f():\n    from typing import cast as c\n    c(int, 1)\n",
            "cast",
            "FAIL",
        ),
        ("from typing import Any\ndef f(x: Any): pass\n", "any_annotation", "FAIL"),
        ("from typing import Any as A\ndef f(x: A): pass\n", "any_annotation", "FAIL"),
        (
            "def f():\n    from typing import Any as A\n    x: A = None\n",
            "any_annotation",
            "FAIL",
        ),
        (
            "def f():\n    import typing as t\n    x: t.Any = None\n",
            "any_annotation",
            "FAIL",
        ),
        (
            "def f(x: A):\n    from typing import Any as A\n",
            "any_annotation",
            "UNKNOWN",
        ),
        ("import typing.foo as t\nx: t.Any = None\n", "any_annotation", "UNKNOWN"),
        ("from .typing import Any\nx: Any = None\n", "any_annotation", "UNKNOWN"),
        (
            "def f():\n    from typing import Any as A\ndef g(x: A): pass\n",
            "any_annotation",
            "UNKNOWN",
        ),
        ("from typing import Any\ndef f(x: 'Any'): pass\n", "any_annotation", "FAIL"),
        (
            "from typing import Any as A, TypeAlias as TA\nRows: TA = list['A | None']\n",
            "any_annotation",
            "FAIL",
        ),
        (
            "from typing import Annotated, Any\nclass C:\n    x: Annotated['Any', 'doc']\n",
            "any_annotation",
            "FAIL",
        ),
        (
            "from typing import Annotated, Any\nclass C:\n    x: Annotated['C', 'Any']\n",
            "any_annotation",
            "PASS",
        ),
        ("x: type(1)\n", "any_annotation", "UNKNOWN"),
        ("x: (int := str)\n", "any_annotation", "UNKNOWN"),
        ("x: 'list[type(1)]'\n", "any_annotation", "UNKNOWN"),
        (
            "from typing import Any, Literal\ndef f(x: Literal['Any']): pass\n",
            "any_annotation",
            "PASS",
        ),
        ("from app.other import Unknown\ndef f(x: Unknown): pass\n", "any_annotation", "UNKNOWN"),
        ("x = None  # type: Unknown\n", "any_annotation", "UNKNOWN"),
        ("def f(x: int): pass\n", "any_annotation", "PASS"),
    ],
)
def test_written_constructs_decide_without_guessing_runtime_text(
    release_core: Path, tmp_path: Path, source: str, construct: str, expected: str
) -> None:
    rule = {
        **RULE,
        "id": "WRITTEN",
        "kind": "forbidden_construct",
        "source": "app.client",
        "constructs": [construct],
        "allowed_sources": [],
        "exact_sources": [],
    }
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[rule])
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WRITTEN"][1] == expected, frame["explained"]
    if source.startswith("compile("):
        assert frame["windows"]["WINDOWS-ACCEPTED"]
