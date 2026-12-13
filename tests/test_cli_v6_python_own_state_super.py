# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A method reached through `super` can run with a receiver that is no instance (AD-2260 own state).

`super(Sub, Sub).patch` and `super().patch` inside a classmethod give the plain function: the call
`.patch(Store, v)` runs it with the class `Store` as `self`, and the write changes `Store`. Each
plant runs under CPython first (the write changes the behaviour of another module), then in the
real core: the write of the method must be a window.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_v6_python_own_state_exposure import STORE, windows

METHOD = "class Local:\n    def patch(self, v):\n        self.page = v\n\n\n"
CHANGE = "lambda self: 'secret'"

PLANTS = {
    # `super()` in a classmethod binds the class: `patch` is the plain function.
    "super() in a classmethod": (
        "from app.store import Store\n" + METHOD + "class Sub(Local):\n    @classmethod\n"
        "    def go(cls, target, v):\n        super().patch(target, v)\n\n\n"
        f"Sub().go(Store, {CHANGE})\n"
    ),
    "super(C, C) of the class": (
        "from app.store import Store\n" + METHOD + "class Sub(Local):\n    pass\n\n\n"
        f"super(Sub, Sub).patch(Store, {CHANGE})\n"
    ),
    "super(C, C) in a function": (
        "from app.store import Store\n" + METHOD + "class Sub(Local):\n    pass\n\n\n"
        f"def go():\n    super(Sub, Sub).patch(Store, {CHANGE})\n\n\ngo()\n"
    ),
    "super() in a staticmethod through the class": (
        "from app.store import Store\n" + METHOD + "class Sub(Local):\n    @staticmethod\n"
        "    def go(target, v):\n        super(Sub, Sub).patch(target, v)\n\n\n"
        f"Sub.go(Store, {CHANGE})\n"
    ),
    "a mixin chain": (
        "from app.store import Store\n" + METHOD + "class Mixin(Local):\n    pass\n\n\n"
        "class Top(Mixin):\n    @classmethod\n    def go(cls, target, v):\n"
        "        super(Mixin, cls).patch(target, v)\n\n\n"
        f"Top().go(Store, {CHANGE})\n"
    ),
}


@pytest.mark.parametrize("name", PLANTS)
def test_a_method_reached_through_super_with_a_foreign_receiver_is_a_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source = PLANTS[name]
    check = (
        "import app.m\nfrom app.store import Store\n"
        "assert Store().page() == 'secret', Store().page()\n"
    )
    root = tmp_path / "repo"
    root.mkdir()
    (root / "src/app").mkdir(parents=True)
    (root / "src/app/__init__.py").write_text("")
    (root / "src/app/store.py").write_text(STORE)
    (root / "src/app/m.py").write_text(source)
    done = subprocess.run(
        [sys.executable, "-c", check], cwd=root / "src", capture_output=True, text=True
    )
    assert done.returncode == 0, (name, done.stderr)
    line = next(
        n for n, text in enumerate(source.splitlines(), 1) if text.strip() == "self.page = v"
    )
    call = next(n for n, text in enumerate(source.splitlines(), 1) if "super(" in text)
    assert windows(release_core, tmp_path / "core", {"m": source}) == [line, call], name


def test_a_subclass_in_another_module_exposes_the_base(release_core: Path, tmp_path: Path) -> None:
    base = METHOD
    other = "from app.m import Local\n\n\nclass Sub(Local):\n    pass\n\n\nSub.patch(object, 1)\n"
    line = next(n for n, t in enumerate(base.splitlines(), 1) if t.strip() == "self.page = v")
    assert windows(release_core, tmp_path, {"m": base, "other": other}) == [line]
