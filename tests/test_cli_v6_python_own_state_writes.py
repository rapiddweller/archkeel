# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The own state of a class (AD-2260 rules 6 and 10): `self.a = v` in a method is no window.

A write on the receiver of a method is a bounded write of the class when the class and its base
chain run only the code of this scan: no base, `object`, an unshadowed builtin, or a bounded class
of the same module; no class keyword, no class decorator, no `__setattr__` or `__delattr__`; the
method has no decorator and never rebinds the receiver. Every other attribute write stays a
window: another parameter, a module object, an alias, a deeper attribute, a closure, a computed
name. Each case runs the real `archkeel validate` on a marker-6 Python tree and reads the windows
of the module under test (cause `escaped_write`).
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import subprocess
from pathlib import Path

import pytest

from archkeel.cli import core_only

GIT = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
}


def window_lines(binary: Path, root: Path, source: str) -> list[tuple[int, str]]:
    """The line and the kind of each window in `app/m.py` that the real core reports."""
    files = {
        "src/app/__init__.py": "",
        "src/app/m.py": source,
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
        'python = "3.12"\n',
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
        ".archkeel.json": json.dumps(
            {"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Own it."]}
        ),
    }
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            core_only.run(["validate", "--root", str(root), "--json"])
    frame = json.loads(output.getvalue())["frame"]
    rows = [row for rows in frame["windows"].values() for row in rows]
    return sorted(
        (row["line"], row["cause"].split(":")[0])
        for row in rows
        if row.get("file") == "src/app/m.py"
    )


def expected(name: str, source: str) -> list[tuple[int, str]]:
    """Each line that ends in `# W` is a window. C4 and C5 are the writes through a name that the
    survey cannot read: their own kind (`dynamic_import`), not an `escaped_write`."""
    kind = "dynamic_import" if name[:2] in {"C4", "C5"} else "escaped_write"
    marked = [n for n, text in enumerate(source.splitlines(), 1) if text.rstrip().endswith("# W")]
    return [(n, kind) for n in marked]


# A line that ends in `# W` is a write that must be a window; every other write must not be.
BOUNDED = {
    "init": "class A:\n    def __init__(self, v):\n        self.a = v\n",
    "annotated": "class A:\n    def __init__(self, v: int):\n        self.a: int = v\n",
    "method": "class A:\n    def set(self, v):\n        self.a = v\n",
    "augmented": "class A:\n    def bump(self):\n        self.n += 1\n",
    "object-base": "class A(object):\n    def __init__(self, v):\n        self.a = v\n",
    "builtin-base": "class E(Exception):\n    def __init__(self, r):\n        self.r = r\n",
}
WINDOWS = {
    # A class with a subclass is not proven (`B.m(other)` reaches the methods of `A`: AD-2260
    # own state, owner steering 2026-12-08): no chain analysis, so the subclass is a window too.
    "S1 a same-module base": (
        "class A:\n    def __init__(self):\n        self.a = 1  # W\n\n\n"
        "class B(A):\n    def __init__(self):\n        self.b = 2  # W\n"
    ),
    "S2 a base chain": (
        "class A:\n    pass\n\n\nclass B(A):\n    pass\n\n\n"
        "class C(B):\n    def __init__(self):\n        self.c = 3  # W\n"
    ),
    "C1 a parameter of a function": "def f(o):\n    o.x = 1  # W\n",
    "C2 another parameter of a method": (
        "class A:\n    def m(self, o):\n        self.a = 1\n        o.x = 2  # W\n"
    ),
    "C3 a module object": "CONFIG = object()\n\n\ndef f():\n    CONFIG.x = 1  # W\n",
    "C3 an imported module": "import os\n\n\ndef f():\n    os.environ_copy = 1  # W\n",
    "C4 setattr": "class A:\n    def m(self, n):\n        setattr(self, n, 1)  # W\n",
    "C4 delattr": "class A:\n    def m(self, n):\n        delattr(self, n)  # W\n",
    "C4 object.__setattr__": (
        "class A:\n    def m(self):\n        object.__setattr__(self, 'a', 1)  # W\n"
    ),
    "C5 __dict__": "class A:\n    def m(self):\n        self.__dict__['a'] = 1  # W\n",
    "C5 vars": "class A:\n    def m(self):\n        vars(self)['a'] = 1  # W\n",
    "C6 an alias of the state": (
        "class A:\n    def m(self):\n        o = self.a\n        o.b = 1  # W\n"
    ),
    "C7 a deeper attribute": "class A:\n    def m(self):\n        self.a.b = 1  # W\n",
    "C8 a closure": (
        "class A:\n    def m(self):\n        def inner():\n            self.x = 1  # W\n"
        "        inner()\n"
    ),
    "C9 a user __setattr__": (
        "class A:\n    def __setattr__(self, k, v):\n        pass\n\n"
        "    def m(self):\n        self.x = 1  # W\n"
    ),
    "C9 a user __delattr__": (
        "class A:\n    def __delattr__(self, k):\n        pass\n\n"
        "    def m(self):\n        self.x = 1  # W\n"
    ),
    "C9 a __setattr__ of a bounded base": (
        "class A:\n    def __setattr__(self, k, v):\n        pass\n\n\n"
        "class B(A):\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C9 __setattr__ assigned in the body": (
        "def hook(self, k, v):\n    pass\n\n\n"
        "class A:\n    __setattr__ = hook\n\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C10 an imported base": (
        "from http.server import HTTPServer\n\n\n"
        "class A(HTTPServer):\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C10 a base of a base from an import": (
        "from http.server import HTTPServer\n\n\nclass A(HTTPServer):\n    pass\n\n\n"
        "class B(A):\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C10 a shadowed builtin": (
        "from collections import OrderedDict as dict\n\n\n"
        "class A(dict):\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C11 a metaclass": "class A(metaclass=type):\n    def m(self):\n        self.x = 1  # W\n",
    "C11 a class decorator": (
        "def deco(c):\n    return c\n\n\n@deco\nclass A:\n    def m(self):\n"
        "        self.x = 1  # W\n"
    ),
    "C12 a rebound receiver": (
        "class A:\n    def m(self, other):\n        self = other\n        self.x = 1  # W\n"
    ),
    "C12 a for target": (
        "class A:\n    def m(self, items):\n        for self in items:\n"
        "            self.x = 1  # W\n"
    ),
    "C13 a staticmethod": (
        "class A:\n    @staticmethod\n    def m(self):\n        self.x = 1  # W\n"
    ),
    "C13 a decorated method": (
        "def deco(f):\n    return f\n\n\nclass A:\n    @deco\n    def m(self):\n"
        "        self.x = 1  # W\n"
    ),
    "C13 a classmethod": ("class A:\n    @classmethod\n    def m(cls):\n        cls.x = 1  # W\n"),
    "C14 a function that is no method": "def m(self):\n    self.x = 1  # W\n",
    "C14 a base that is a class of a function": (
        "def make():\n    class A:\n        pass\n\n    return A\n\n\n"
        "class B(make()):\n    def m(self):\n        self.x = 1  # W\n"
    ),
}


@pytest.mark.parametrize("name", BOUNDED)
def test_a_write_on_the_receiver_of_a_bounded_class_is_no_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    assert window_lines(release_core, tmp_path, BOUNDED[name]) == []


@pytest.mark.parametrize("name", WINDOWS)
def test_every_other_attribute_write_stays_a_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source = WINDOWS[name]
    assert window_lines(release_core, tmp_path, source) == expected(name, source)
