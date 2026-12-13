# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The adversarial forms of the own-state review (ADVERSARIAL-PY-OWNSTATE-1) as regression tests.

Each form calls a method of `Local` with the class `Store` as `self`, so that `self.page = v`
changes `Store` for every module. CPython proves the change first; the real core must then report a
window at the write (AD-2260 rules 6 and 10). The ordinary instance control stays no window.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_v6_python_own_state_exposure import STORE, windows

CLASS = "class Local:\n    def patch(self, v):\n        self.page = v\n\n\n"
CHANGE = "lambda self: 'secret'"
IMPORT = "from app.store import Store\n"

FORMS = {
    "a direct unbound call": f"Local.patch(Store, {CHANGE})\n",
    "functools.partial": f"import functools\nfunctools.partial(Local.patch, Store, {CHANGE})()\n",
    "map": f"list(map(Local.patch, [Store], [{CHANGE}]))\n",
    "getattr": f"getattr(Local, 'patch')(Store, {CHANGE})\n",
    "__dict__": f"Local.__dict__['patch'](Store, {CHANGE})\n",
    "vars": f"vars(Local)['patch'](Store, {CHANGE})\n",
    "a subclass": f"class Sub(Local):\n    pass\n\n\nSub.patch(Store, {CHANGE})\n",
    "a method copied to another class": (
        f"class Other:\n    pass\n\n\nOther.patch = Local.patch\nOther.patch(Store, {CHANGE})\n"
    ),
    "a method in a dict": f"table = {{'p': Local.patch}}\ntable['p'](Store, {CHANGE})\n",
    "a method in a list": f"table = [Local.patch]\ntable[0](Store, {CHANGE})\n",
    "a thread target": (
        f"import threading\nthreading.Thread(target=Local.patch, args=(Store, {CHANGE})).run()\n"
    ),
    "a key function": f"sorted([Store], key=lambda s: Local.patch(s, {CHANGE}) or 0)\n",
    "a copy of the class": f"import copy\ncopy.copy(Local).patch(Store, {CHANGE})\n",
    "type() with the class as base": (f"X = type('X', (Local,), {{}})\nX.patch(Store, {CHANGE})\n"),
    "a staticmethod alias": (
        f"class Sub:\n    go = staticmethod(Local.patch)\n\n\nSub.go(Store, {CHANGE})\n"
    ),
    "__init_subclass__": (
        "class Hook(Local):\n    def __init_subclass__(cls, **kw):\n"
        f"        Local.patch(Store, {CHANGE})\n\n\nclass Sub(Hook):\n    pass\n"
    ),
}


@pytest.mark.parametrize("name", FORMS)
def test_a_form_that_changes_a_foreign_class_stays_a_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source = IMPORT + CLASS + FORMS[name]
    root = tmp_path / "repo"
    (root / "src/app").mkdir(parents=True)
    (root / "src/app/__init__.py").write_text("")
    (root / "src/app/store.py").write_text(STORE)
    (root / "src/app/m.py").write_text(source)
    done = subprocess.run(
        [
            sys.executable,
            "-c",
            "import app.m; from app.store import Store; assert Store().page() == 'secret'",
        ],
        cwd=root / "src",
        capture_output=True,
        text=True,
    )
    assert done.returncode == 0, (name, done.stderr)
    line = next(n for n, t in enumerate(source.splitlines(), 1) if t.strip() == "self.page = v")
    # A class write and a method reference can share one line.
    threats = [
        n
        for n, text in enumerate(source.splitlines(), 1)
        for operation in ("Local.patch", "Local.__dict__", "Sub.patch", "Other.patch", "Sub.go")
        if operation in text
    ]
    assert windows(release_core, tmp_path / "core", {"m": source}) == [line, *threats], name


def test_the_ordinary_instance_control_is_no_window(release_core: Path, tmp_path: Path) -> None:
    source = IMPORT + CLASS + "Local().patch(1)\n"
    assert windows(release_core, tmp_path, {"m": source}) == []
