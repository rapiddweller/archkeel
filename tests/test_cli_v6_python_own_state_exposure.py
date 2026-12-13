# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A method of an exposed class is no own state (AD-2260 rules 6 and 10).

`self.a = v` is own state only when `self` is an instance. A method is a plain function:
`Local.patch(Store)` runs it with the class `Store` as `self` and the write changes `Store`
(CPython proves it: each plant that must stay a window changes the behaviour of another module).
A class whose name can reach a call of its methods without an instance is exposed: it is read
other than as the callee of a construction, as a base, or in an annotation, in its module or in
another module of the scan. Each case runs the real core on a marker-6 Python tree. A line that
ends in `# W` must be a window; every other write must not be.
"""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path

import pytest
from test_cli_v6_python_own_state_writes import GIT

from archkeel.cli import core_only

STORE = "class Store:\n    def page(self): return 'store'\n"
WRITE = "    def set(self, v):\n        self.page = v{mark}\n"


def windows(binary: Path, root: Path, files: dict[str, str]) -> list[int]:
    """The lines of the windows in `src/app/m.py` that the real core reports."""
    tree = {
        "src/app/__init__.py": "",
        "src/app/store.py": STORE,
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
        'python = "3.12"\n',
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
        ".archkeel.json": json.dumps(
            {"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Own it."]}
        ),
        **{f"src/app/{name}.py": text for name, text in files.items()},
    }
    for name, text in tree.items():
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
    return sorted(row["line"] for row in rows if row.get("file") == "src/app/m.py")


CLASS = "class Local:\n" + WRITE.format(mark="  # W") + "\n\n"
QUIET = "class Local:\n" + WRITE.format(mark="") + "\n\n"

# (module m.py, a second module or none)
EXPOSED = {
    # The Studio owner's plant `method-parameter`: the method runs with the class `Store` as self.
    "unbound call in the module": (
        "from app.store import Store\n" + CLASS + "Local.set(Store, lambda self: 'secret')\n",
        None,
    ),
    "unbound call in another module": (
        CLASS,
        "from app.m import Local\nfrom app.store import Store\nLocal.set(Store, 1)\n",
    ),
    "unbound call through the module": (
        CLASS,
        "import app.m as mod\nfrom app.store import Store\nmod.Local.set(Store, 1)\n",
    ),
    "unbound call through the dotted name": (
        CLASS,
        "import app.m\nfrom app.store import Store\napp.m.Local.set(Store, 1)\n",
    ),
    "the class as a value": (CLASS + "REGISTRY = [Local]\n", None),
    "the class as an argument": (CLASS + "print(Local)\n", None),
    "the class of an instance": (
        "class Local:\n    def set(self, v):\n        self.page = v  # W\n\n"
        "    def again(self, v):\n        type(self).set(v, v)\n",
        None,
    ),
    "the __class__ of an instance": (
        "class Local:\n    def set(self, v):\n        self.page = v  # W\n\n"
        "    def again(self, v):\n        self.__class__.set(v, v)\n",
        None,
    ),
    "a subclass reaches the base": (
        CLASS + "class Sub(Local):\n    pass\n\n\nSub.set(object, 1)\n",
        None,
    ),
    # Any occurrence of the name in another module makes the class not proven (owner decision
    # 2026-12-08: a name-based presence check), also a plain construction.
    "a construction in another module": (CLASS, "from app.m import Local\nx = Local()\n"),
    "a star import": (CLASS, "from app.m import *\nLocal.set(object, 1)\n"),
    # Any subclass makes the class not proven: no chain analysis (owner steering 2026-12-08).
    "a subclass that nothing reaches": (
        CLASS + "class Sub(Local):\n    pass\n\n\nx = Sub()\n",
        None,
    ),
}

BOUNDED = {
    "a construction in the module": (QUIET + "x = Local()\n", None),
    "an annotation": (QUIET + "def f(x: Local) -> Local:\n    return x\n", None),
}


@pytest.mark.parametrize("name", EXPOSED)
def test_a_class_that_a_method_can_reach_without_an_instance_stays_a_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source, other = EXPOSED[name]
    files = {"m": source, **({"other": other} if other else {})}
    # The write is on the line that holds `self.page = v`, whatever mark the plant carries.
    line = next(
        n for n, text in enumerate(source.splitlines(), 1) if text.strip().startswith("self.page")
    )
    threats = {
        "unbound call in the module": [7],
        "the class of an instance": [6],
        "the __class__ of an instance": [6],
        "a subclass reaches the base": [10],
    }
    assert windows(release_core, tmp_path, files) == [line, *threats.get(name, [])], name


@pytest.mark.parametrize("name", BOUNDED)
def test_a_class_that_only_constructs_keeps_its_own_state(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source, other = BOUNDED[name]
    files = {"m": source, **({"other": other} if other else {})}
    assert windows(release_core, tmp_path, files) == []
