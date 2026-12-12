# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1152 and #2142: a module can flow through an attribute read.

CPython 3.12 imports `app.lib` in each plant. The written `NO-LIB` rule can pass when the
import happens at run time. In that case, the frame must link an open window to the rule.
Each control leaves `app.lib` unloaded. A receiver without a proof can still leave a window.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from core_support import runtime_status
from python_stdlib_importer_plants import quiet
from test_collector_false_pass_python_trojan_attribute import _loads_lib, _root, _verdict

pytestmark = pytest.mark.skipif(shutil.which("python3.12") is None, reason="Python is the oracle")

RUN = "('import app.lib')"
UTIL = "import cProfile as cp\n\nvalue = 1\n"
IMPORT = "from app import util\n"
CALL_CLASS = (
    "def f():\n            k = K()\n            x = k.cp\n            x.run" + RUN + "\n        f()"
)
FACTORY = (
    "def wrap(c):\n    class W:\n        def __new__(cls):\n            return util\n"
    "    return W\n\n\n"
)
ALLOC = "class Alloc:\n    def __new__(cls):\n        return util\n\n\n"
# name -> (consumer imports, consumer call, util source, mid source[, extra files])
PLANTS = {
    "getattr with a literal name": (IMPORT, "getattr(util, 'cp').run" + RUN, UTIL, ""),
    "getattr bound to a name": (
        IMPORT,
        "m = getattr(util, 'cp')\n        m.run" + RUN,
        UTIL,
        "",
    ),
    "attribute read bound to a name": (IMPORT, "cp = util.cp\n        cp.run" + RUN, UTIL, ""),
    "value in a dict": (IMPORT, "d = {'m': util.cp}\n        d['m'].run" + RUN, UTIL, ""),
    "value in an attribute": (
        IMPORT + "import types\n\nh = types.SimpleNamespace()\n",
        "h.m = util.cp\n        h.m.run" + RUN,
        UTIL,
        "",
    ),
    "vars with a literal key": (IMPORT, "vars(util)['cp'].run" + RUN, UTIL, ""),
    "__dict__ with a literal key": (IMPORT, "util.__dict__['cp'].run" + RUN, UTIL, ""),
    "two-hop from import, read of the alias": (
        "from app.mid import q2\n",
        "q2.run" + RUN,
        UTIL,
        "from app.util import cp as q2\n",
    ),
    "two-hop from import, read through the middle module": (
        "from app import mid\n",
        "mid.q2.run" + RUN,
        UTIL,
        "from app.util import cp as q2\n",
    ),
    "self attribute that the class assigns from the module": (
        IMPORT,
        "class K:\n            def __init__(self):\n                self.cp = util.cp\n"
        "            def go(self):\n                self.cp.run" + RUN + "\n        K().go()",
        UTIL,
        "",
    ),
    "read of the name on a self that is a module": (
        IMPORT,
        "class K:\n            def go(self):\n                m = self.cp\n"
        "                m.run" + RUN + "\n        K.go(util)",
        UTIL,
        "",
    ),
    "getattr of the name on self": (
        IMPORT,
        "class K:\n            def __init__(self):\n                self.x = util\n"
        "            def go(self):\n                getattr(self.x, 'cp').run"
        + RUN
        + "\n        K().go()",
        UTIL,
        "",
    ),
    "vars of an instance": (
        IMPORT,
        "class K:\n            def __init__(self):\n                self.cp = util.cp\n"
        "            def go(self):\n                vars(self)['cp'].run"
        + RUN
        + "\n        K().go()",
        UTIL,
        "",
    ),
    "unbound method called with the module": (
        IMPORT
        + "\n\nclass K:\n    def go(self):\n        x = self.cp\n        x.run"
        + RUN
        + "\n\n\n",
        "K.go(util)",
        UTIL,
        "",
    ),
    "class that assigns an allocation method": (
        IMPORT + "\n\ndef create(cls):\n    return util\n\n\nclass K:\n    __new__ = create\n\n\n",
        "k = K()\n        x = k.cp\n        x.run" + RUN,
        UTIL,
        "",
    ),
    "base named like a library base, qualified": (
        IMPORT + "from app import mid\n\n\nclass K(mid.ABC):\n    pass\n\n\n",
        "k = K()\n        x = k.cp\n        x.run" + RUN,
        UTIL,
        "from app import util\n\n\nclass ABC:\n    def __new__(cls):\n        return util\n",
    ),
    "project decorator named dataclass": (
        IMPORT + "\n\ndef dataclass(c):\n    class W:\n        def __new__(cls):\n"
        "            return util\n"
        "    return W\n\n\n@dataclass\nclass K:\n    pass\n\n\n",
        "k = K()\n        x = k.cp\n        x.run" + RUN,
        UTIL,
        "",
    ),
    "class name that the defining module binds again": (
        IMPORT + "from app.mid import K\n\n\n",
        CALL_CLASS,
        UTIL,
        "from app import util\n\n\nclass K:\n    pass\n\n\n"
        "def alloc():\n    return util\n\n\nK = alloc\n",
    ),
    "subscripted project base": (
        IMPORT + "\n\nclass Redirect:\n    def __new__(cls):\n        return util\n\n\n"
        "class B:\n    def __class_getitem__(cls, item):\n        return Redirect\n\n\n"
        "class K(B[int]):\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "builtin base name that the module binds again": (
        IMPORT + "\n\n" + ALLOC + "Exception = Alloc\n\n\nclass K(Exception):\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "class replaced through an alias of its module": (
        IMPORT + "from app import mid\n\n\ndef alloc():\n    return util\n\n\nmid.K = alloc\n"
        "from app.mid import K\n\n\n",
        CALL_CLASS,
        UTIL,
        "class K:\n    pass\n",
    ),
    "allocation hook that a class body imports": (
        IMPORT + "\n\nclass K:\n    from app.mid import alloc as __new__\n\n\n",
        CALL_CLASS,
        UTIL,
        "from app import util\n\n\ndef alloc(cls):\n    return util\n",
    ),
    "decorator that an import binds and the module binds again": (
        IMPORT
        + "from dataclasses import dataclass\n\n\n"
        + FACTORY
        + "dataclass = wrap\n\n\n@dataclass\nclass K:\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "called decorator that returns its argument": (
        IMPORT
        + "from typing import final\n\n\n"
        + FACTORY
        + "@final(wrap)\nclass K:\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "allocation hook that a match statement binds": (
        IMPORT + "\n\ndef alloc(cls):\n    return util\n\n\nclass K:\n    match alloc:\n"
        "        case __new__:\n            pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "allocation hook that an assignment value binds": (
        IMPORT
        + "\n\ndef alloc(cls):\n    return util\n\n\nclass K:\n    x = (__new__ := alloc)\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "library base that the module binds again": (
        IMPORT
        + "from abc import ABC\n\n\n"
        + ALLOC
        + "ABC = Alloc\n\n\nclass K(ABC):\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "allocation hook that a method default binds": (
        IMPORT + "\n\ndef alloc(cls):\n    return util\n\n\n"
        "class K:\n    def m(self, a=(__new__ := alloc)):\n        pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "decorator that an attribute write replaces": (
        IMPORT
        + "import dataclasses as dc\n\n\n"
        + FACTORY
        + "dc.dataclass = wrap\n\n\n@dc.dataclass\nclass K:\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "allocation hook that a field annotation binds": (
        IMPORT
        + "\n\ndef alloc(cls):\n    return util\n\n\nclass K:\n    x: (__new__ := alloc)\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
    ),
    "decorator from a source module that shadows the library": (
        IMPORT + "from dataclasses import dataclass\n\n\n@dataclass\nclass K:\n    pass\n\n\n",
        CALL_CLASS,
        UTIL,
        "",
        {
            "src/dataclasses.py": "from app import util\n\n\ndef dataclass(c):\n"
            "    class W:\n        def __new__(cls):\n            return util\n    return W\n"
        },
    ),
    "alias of an import that the module binds again": (
        IMPORT + "from app.mid import K\n\n\ndef alloc():\n    return util\n\n\n"
        "K = alloc\nAlias = K\n\n\n",
        "def f():\n            k = Alias()\n            x = k.cp\n            x.run"
        + RUN
        + "\n        f()",
        UTIL,
        "class K:\n    pass\n",
    ),
    "module passed as a parameter": (
        IMPORT,
        "def f(m):\n            x = m.cp\n            x.run" + RUN + "\n        f(util)",
        UTIL,
        "",
    ),
    "module set onto an instance": (
        IMPORT + "import types\n\nh = types.SimpleNamespace()\n",
        "setattr(h, 'cp', util)\n        y = h.cp\n        y.cp.run" + RUN,
        UTIL,
        "",
    ),
    "local rebound to the module": (
        IMPORT,
        "def f():\n            x = 'a'\n            x = util\n            y = x.cp\n"
        "            y.run" + RUN + "\n        f()",
        UTIL,
        "",
    ),
    "warnings on an unproved receiver": (
        IMPORT,
        "def use(receiver):\n            receiver.warnings._getcategory('app.lib.Category')\n"
        "        use(util)",
        "import warnings\n",
        "",
        {"src/app/lib/__init__.py": "class Category(Warning):\n    pass\n"},
    ),
}
CONTROLS = {
    "getattr of a number": (IMPORT, "getattr(util, 'value')", UTIL, ""),
    "attribute read of a number": (IMPORT, "n = util.value", UTIL, ""),
    "dict of a number": (IMPORT, "d = {'m': util.value}\n        d['m']", UTIL, ""),
    "vars with a literal key of a number": (IMPORT, "vars(util)['value']", UTIL, ""),
    "dict key of a number": (IMPORT, "util.__dict__['value']", UTIL, ""),
    "two-hop from import of a number": (
        "from app.mid import q2\n",
        "q2",
        UTIL,
        "from app.util import value as q2\n",
    ),
}
OPEN_CONTROLS = {
    "setattr of the name": (IMPORT, "setattr(util, 'cp', 1)", UTIL, ""),
    "delattr of the name": (IMPORT, "delattr(util, 'cp')", UTIL, ""),
    "local that holds a string": (
        IMPORT,
        "def f():\n            x = 'a'\n            return x.cp\n        f()",
        UTIL,
        "",
    ),
    "local that holds an instance of a project class": (
        IMPORT + "\n\nclass K:\n    pass\n\n\n",
        "def f():\n            k = K()\n            return k.cp\n        f()",
        UTIL,
        "",
    ),
    "warnings on a dataclass instance": (
        "from dataclasses import dataclass\n"
        + IMPORT
        + "\n@dataclass\nclass Message:\n    warnings: int\n",
        "message = Message(1)\n        message.warnings",
        "import warnings\n",
        "",
    ),
}


def _run(tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, plant: tuple):
    imports, call, util, mid, *extras = plant
    root = _root(tmp_path, quiet(imports, call))
    (root / "src/app/util.py").write_text(util)
    (root / "src/app/mid.py").write_text(mid)
    if extras:
        for name, text in extras[0].items():
            (root / name).write_text(text)
    return root, _verdict(root, release_core, monkeypatch)["frame"]


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_module_read_as_an_attribute_of_a_project_module_is_never_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root, frame = _run(tmp_path, release_core, monkeypatch, PLANTS[name])

    assert _loads_lib(root), "CPython must import app.lib: the plant is real"
    status = runtime_status(frame, "NO-LIB")
    assert status in {"FAIL", "UNKNOWN"}, frame
    if status == "UNKNOWN":
        assert frame["status"] == "FAIL"
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
        links = frame["rule_windows"]["NO-LIB"]["ids"]
        assert any(
            window["id"] in links and window["diagnosis"] == "runtime_selection"
            for window in frame["windows"]["WINDOWS-ACCEPTED"]
        )


@pytest.mark.parametrize("name", sorted(CONTROLS))
def test_an_attribute_of_a_project_module_that_holds_no_such_module_stays_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root, frame = _run(tmp_path, release_core, monkeypatch, CONTROLS[name])

    assert not _loads_lib(root), "CPython must leave app.lib unloaded: the control is clean"
    assert runtime_status(frame, "NO-LIB") == "PASS", frame


@pytest.mark.parametrize("name", sorted(OPEN_CONTROLS))
def test_a_control_with_an_unproved_receiver_does_not_fail_the_written_rule(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root, frame = _run(tmp_path, release_core, monkeypatch, OPEN_CONTROLS[name])

    assert not _loads_lib(root), "CPython must leave app.lib unloaded: the control is clean"
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame


def test_a_store_through_vars_of_a_project_module_is_a_window_not_a_clean_control(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-2260 rule 3: `vars(util)[name] = v` writes the namespace of a module of the scan through
    `__dict__`. CPython leaves `app.lib` unloaded (the store is harmless here), but the scan cannot
    bound a namespace write, so the write is a window at its site: the written rule keeps its
    door verdict and the acceptance rule FAILs. Red on `release/5.0` too: it was never a clean
    control under the window model (found 2026-12-08; not caused by the own-state rule)."""
    root, frame = _run(
        tmp_path, release_core, monkeypatch, (IMPORT, "vars(util)['cp'] = 1", UTIL, "")
    )

    assert not _loads_lib(root), "CPython must leave app.lib unloaded"
    assert frame["rules"]["NO-LIB"][1] == "PASS", frame["rules"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert any(
        window["cause"] == "dynamic_import: __dict__" and window["file"] == "src/app/consumer.py"
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    ), frame["windows"]
