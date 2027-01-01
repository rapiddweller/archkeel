# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4112: a written member read keeps its site, also when the type report has a gap."""

import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest
from contract_tree import node
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_unread_members import MIDDLE, OPAQUE, PLANNED, RECORD, grant, python

HEAD = "from app.store.vault import Vault as Vault\n"
MODES = pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])


def requires(
    core: Path, root: Path, static: bool, read: str, **options: Any
) -> tuple[str, list[tuple[str, str]], list[str]]:
    """The verdict, each denied member with its file and line, and the reasons that hold."""
    python(core, root, "watch", read=read, **options)
    if static:
        path = root / ".archkeel.json"
        path.write_text(
            json.dumps({**json.loads(path.read_text()), "contract_mode": "static_structure"})
        )
        commit_tree(root)
    frame = json.loads(command(core, root, "--json").stdout)["frame"]
    places = frame["locations"]
    denied = [
        (row["target"], *(f"{places[at]['path']}:{places[at]['line']}" for at in row["evidence"]))
        for row in frame["details"].get("REQUIRES", [])
    ]
    held = [
        f"{places[at]['path']}:{places[at]['line']} {item['reason']}"
        for item in frame["verification"]["access_conformance"]["items"]
        if item["verdict"] == "undecided"
        for at in item["evidence"]
    ]
    return frame["rules"]["REQUIRES"][1], denied, held


CODE = "app.store.vault:opaque:Vault.code"
VIEW = "src/app/page/view.py"
SCOPES = {
    "function": ("def show(v: Vault):\n    return v.code\n", 3),
    "lambda": ("def show(v: Vault):\n    return lambda: v.code\n", 3),
    "nested function": (
        "def show(v: Vault):\n    def inner():\n        return v.code\n    return inner\n",
        4,
    ),
    "default value": ("def show(x=Vault.code):\n    return x\n", 2),
    "class body": ("class View:\n    value = Vault.code\n", 3),
    "decorated": (
        "from functools import cache\n@cache\ndef show(v: Vault):\n    return v.code\n",
        5,
    ),
    "getter": (
        "class View:\n    v: Vault\n    @property\n    def seen(self):\n"
        "        return self.v.code\n",
        6,
    ),
}


@MODES
@pytest.mark.parametrize("scope", SCOPES)
def test_a_read_has_one_site_in_each_scope(
    release_core: Path, tmp_path: Path, scope: str, static: bool
) -> None:
    text, line = SCOPES[scope]
    found = requires(release_core, tmp_path, static, HEAD + text)
    assert found == ("FAIL", [(CODE, f"{VIEW}:{line}")], [])


@MODES
@pytest.mark.parametrize(
    ("text", "expected", "line"),
    [
        ("def show(v):\n    return lambda: v.code\n", "UNKNOWN", 2),
        ("def show(v):\n    return lambda: v.other\n", "PASS", 2),
        ("def show(v):\n    if False:\n        return lambda: v.code\n", "PASS", None),
    ],
)
def test_an_untyped_read_in_a_lambda_follows_the_name(
    release_core: Path, tmp_path: Path, text: str, expected: str, line: int | None, static: bool
) -> None:
    verdict, denied, held = requires(release_core, tmp_path, static, text)
    assert (verdict, denied) == (expected, [])
    assert [row.split()[0] for row in held] == ([f"{VIEW}:{line}"] if line else [])


LATE = """\
class Vault:
    def __init__(self) -> None:
        self.late = 1

    def open(self) -> int:
        return 1
"""
INDEX = "../types/pyrefly.pysa.json"
EDIT = f'"$REAL" "$@"; s=$?; "$PY" -c \'import json; p="{INDEX}"; d=json.load(open(p))\n'
EDIT += 'm=d["modules"]\n'
SAVE = '\njson.dump(d,open(p,"w"))\'; exit $s'
FAULTS = {
    "none": 'exec "$REAL" "$@"',
    "stopped": "exit 42",
    "no report": "exit 0",
    "damaged": f'"$REAL" "$@"; s=$?; echo "{{" > {INDEX}; exit $s',
    "no modules": f"{EDIT}m.clear(){SAVE}",
    "no provider": (
        f'{EDIT}[m.pop(k) for k in list(m) if m[k]["module_name"]=="app.store.vault"]{SAVE}'
    ),
    "no path": (
        f'{EDIT}[v["source_path"].clear() for v in m.values()'
        f' if v["module_name"]=="app.store.vault"]{SAVE}'
    ),
    "no definitions": (
        f'{EDIT}[v.pop("info_filename") for v in m.values() if v["module_name"]=="app.store.vault"]'
        f"{SAVE}"
    ),
}


def faulty(release_core: Path, directory: Path, fault: str) -> Path:
    """A core whose Pyrefly gives a complete link index and a type report with a fault."""
    core = directory / release_core.name
    directory.mkdir()
    shutil.copy2(release_core, core)
    helper = core.with_name("pyrefly")
    real = release_core.resolve().with_name("pyrefly")
    helper.write_text(
        f"#!/bin/sh\nREAL='{real}'; PY='{sys.executable}'\n"
        f'case "$*" in *--report-pysa*) ;; *) exec "$REAL" "$@";; esac\n{FAULTS[fault]}\n'
    )
    helper.chmod(0o755)
    return core


@pytest.mark.skipif(os.name == "nt", reason="the replaced helper is a POSIX script")
@MODES
@pytest.mark.parametrize("fault", FAULTS)
@pytest.mark.parametrize(
    ("store", "read", "member"),
    [
        (OPAQUE, "v.late", "app.store.vault:opaque:Vault.late"),
        (PLANNED, "v.open()", "app.store.vault:planned:Vault.open"),
    ],
    ids=["field", "call"],
)
def test_a_gap_in_the_type_report_is_no_pass(
    release_core: Path,
    tmp_path: Path,
    fault: str,
    store: dict[str, Any],
    read: str,
    member: str,
    static: bool,
) -> None:
    core = faulty(release_core, tmp_path / "bin", fault)
    text = f"{HEAD}def show(v: Vault):\n    return {read}\n"
    more = {"src/app/store/vault.py": LATE}
    verdict, denied, held = requires(core, tmp_path / "p", static, text, store=store, more=more)
    if fault == "none":
        assert (verdict, denied, held) == ("FAIL", [(member, f"{VIEW}:3")], [])
    else:
        assert (verdict, denied) == ("UNKNOWN", [])
        assert [row.split()[0] for row in held] == [f"{VIEW}:3"]


DOOR = "from app.middle.door import Vault\nclass Own:\n    code = 0\n"
DOOR += "def show(v: {}):\n    return v.code\n"
GRANTED = grant("store", "app.store.vault", uses=[{"type": "Vault", "members": ["code"]}])


@MODES
@pytest.mark.parametrize(
    ("value", "granted", "expected"),
    [
        ("Vault", False, "FAIL"),
        ("Own", False, "PASS"),
        ("Vault | Own", False, "UNKNOWN"),
        ("Own | Vault", False, "UNKNOWN"),
        ("Vault | Own", True, "PASS"),
    ],
)
def test_a_value_with_several_classes_through_a_facade(
    release_core: Path, tmp_path: Path, value: str, granted: bool, expected: str, static: bool
) -> None:
    """The reader has no grant to the owner of `Vault`. A second class does not hide the read."""
    door = grant("middle", "app.middle.door")
    nodes = {
        "src/app/middle": node(
            "middle", modules=["app.middle.door"], requires=[grant("store", "app.store.vault")]
        ),
        "src/app/page": node("page", requires=[door, GRANTED] if granted else [door]),
    }
    store = {"types": [RECORD]} if granted else OPAQUE
    verdict, _, held = requires(
        release_core,
        tmp_path,
        static,
        DOOR.format(value),
        store=store,
        more=MIDDLE,
        nodes=nodes,
    )
    assert verdict == expected
    assert [row.split()[0] for row in held] == ([f"{VIEW}:5"] if expected == "UNKNOWN" else [])


SIBLINGS = "class Vault:\n    code = 7\nclass A(Vault): pass\nclass B(Vault): pass\n"


@MODES
@pytest.mark.parametrize("value", ["A", "A | B"])
@pytest.mark.parametrize("granted", [False, True])
def test_classes_with_one_and_the_same_member_are_one_access(
    release_core: Path, tmp_path: Path, value: str, granted: bool, static: bool
) -> None:
    read = f"from app.store.vault import A, B\ndef show(v: {value}):\n    return v.code\n"
    options = {"store": {"types": [RECORD]}, "page": GRANTED} if granted else {}
    more = {"src/app/store/vault.py": SIBLINGS}
    found = requires(release_core, tmp_path, static, read, more=more, **options)
    assert found == (("PASS", [], []) if granted else ("FAIL", [(CODE, f"{VIEW}:3")], []))


MIXED = """\
import plugin
import typing
from abc import ABCMeta
from collections import namedtuple
from collections.abc import Mapping
from enum import Enum
from typing import Generic, Generic as Again, NewType, TypeVar
try:
    import optional
except ImportError:
    optional = None

T = TypeVar("T")
Renamed = plugin.Thing
New = NewType("New", plugin.Thing)
class Protocol: pass
class Vault:
    def get(self, key, default=None): return default
class Mixed({}): pass
class Below(Mixed): pass
"""
GET = {
    "provides": [
        {
            "id": "api",
            "operations": [
                {"name": "get", "binding": "app.store.vault.Vault:get", "lifecycle": "planned"}
            ],
        }
    ]
}


@MODES
@pytest.mark.parametrize("name", ["Mixed", "Below"])
@pytest.mark.parametrize(
    ("bases", "expected"),
    [
        ("Vault", "FAIL"),
        ("Vault, dict", "FAIL"),
        # `dict` declares `get`, and Python finds it first.
        ("dict, Vault", "PASS"),
        ("Mapping[str, int], Vault", "PASS"),
        # The report shows that these classes have no `get`.
        ("Exception, Vault", "FAIL"),
        ("Generic[T], Vault", "FAIL"),
        ("Again[T], Vault", "FAIL"),
        ("typing.Generic[T], Vault", "FAIL"),
        ("Vault, metaclass=ABCMeta", "FAIL"),
        ("namedtuple('Pair', 'a b'), Vault", "FAIL"),
        ("str, Enum, Vault", "FAIL"),
        # The package is not installed, so nobody knows if its class has `get`.
        ("plugin.Thing, Vault", "UNKNOWN"),
        ("plugin.Box[int], Vault", "UNKNOWN"),
        ("Renamed, Vault", "UNKNOWN"),
        ("optional.Thing, Vault", "UNKNOWN"),
        ("New, Vault", "UNKNOWN"),
        ("plugin.with_metaclass(ABCMeta), Vault", "UNKNOWN"),
        # The place of the missing base does not count.
        ("Vault, plugin.Thing", "UNKNOWN"),
        ("Vault, *[dict]", "UNKNOWN"),
        # A form name of an unknown package is a missing base.
        ("plugin.Generic[T], Vault", "UNKNOWN"),
        # Classes of the project with a form name are listed bases.
        ("Protocol, Vault", "FAIL"),
    ],
)
def test_the_first_class_in_the_base_order_owns_the_member(
    release_core: Path, tmp_path: Path, bases: str, expected: str, name: str, static: bool
) -> None:
    read = f"from app.store.vault import {name}\ndef show(v: {name}):\n    return v.get('k')\n"
    more = {"src/app/store/vault.py": MIXED.format(bases)}
    verdict, denied, held = requires(release_core, tmp_path, static, read, store=GET, more=more)
    assert verdict == expected, held
    member = ("app.store.vault:planned:Vault.get", f"{VIEW}:3")
    assert denied == ([member] if expected == "FAIL" else [])
    assert [row.split()[0] for row in held] == ([f"{VIEW}:3"] if expected == "UNKNOWN" else [])


OWN = """\
import plugin
class Vault:
    def get(self): return 1
class Mixed({}):
    def get(self): return 2
"""


@MODES
@pytest.mark.parametrize("bases", ["plugin.Thing, Vault", "plugin.Thing"])
def test_a_member_of_the_class_itself_needs_no_complete_base_list(
    release_core: Path, tmp_path: Path, bases: str, static: bool
) -> None:
    read = "from app.store.vault import Mixed\ndef show(v: Mixed):\n    return v.get()\n"
    store = {
        "provides": [
            {
                "id": "api",
                "operations": [
                    {"name": "get", "binding": "app.store.vault.Mixed:get", "lifecycle": "planned"}
                ],
            }
        ]
    }
    more = {"src/app/store/vault.py": OWN.format(bases)}
    found = requires(release_core, tmp_path, static, read, store=store, more=more)
    assert found == ("FAIL", [("app.store.vault:planned:Mixed.get", f"{VIEW}:3")], [])


@MODES
@pytest.mark.parametrize(
    ("bases", "expected"),
    [
        ("Vault", "FAIL"),
        ("Shape, Vault", "FAIL"),
        ("plugin.Thing, Vault", "UNKNOWN"),
    ],
)
def test_super_needs_the_complete_base_list(
    release_core: Path, tmp_path: Path, bases: str, expected: str, static: bool
) -> None:
    read = (
        "import plugin\nfrom typing import Protocol as Shape\n"
        "from app.store.vault import Vault\n"
        f"class View({bases}):\n    def get(self): return super().get()\n"
    )
    more = {"src/app/store/vault.py": OWN.format("Vault")}
    verdict, denied, held = requires(release_core, tmp_path, static, read, store=GET, more=more)
    assert verdict == expected, held
    member = ("app.store.vault:planned:Vault.get", f"{VIEW}:5")
    assert denied == ([member] if expected == "FAIL" else [])
    # `plugin.Thing` in the class line is an access too, but its name is not restricted.
    assert (f"{VIEW}:5" in [row.split()[0] for row in held]) == (expected == "UNKNOWN")


@MODES
@pytest.mark.parametrize(
    ("bases", "expected"), [("Vault", "FAIL"), ("plugin.Thing, Vault", "UNKNOWN")]
)
def test_a_child_in_another_file_has_the_gap_of_its_base(
    release_core: Path, tmp_path: Path, bases: str, expected: str, static: bool
) -> None:
    child = "from app.store.vault import Mixed\nclass Child(Mixed): pass\n"
    more = {"src/app/store/vault.py": MIXED.format(bases), "src/app/page/child.py": child}
    read = "from app.page.child import Child\ndef show(v: Child):\n    return v.get('k')\n"
    verdict, denied, held = requires(release_core, tmp_path, static, read, store=GET, more=more)
    assert verdict == expected, held
    assert denied == (
        [("app.store.vault:planned:Vault.get", f"{VIEW}:3")] if expected == "FAIL" else []
    )
    assert [row.split()[0] for row in held] == ([f"{VIEW}:3"] if expected == "UNKNOWN" else [])


NOT_LISTED = pytest.mark.xfail(strict=True, reason="#3248: a library base can have the member")


@MODES
@pytest.mark.parametrize(
    ("bases", "read", "expected"),
    [
        pytest.param("dict", "v.missing", "UNKNOWN", marks=NOT_LISTED),
        pytest.param("Vault, dict", "v.missing", "UNKNOWN", marks=NOT_LISTED),
        ("dict", "v.keys()", "PASS"),
        ("Exception", "v.args", "PASS"),
        ("dict", "Mixed.__name__", "PASS"),
    ],
)
def test_a_member_that_no_class_of_the_base_order_has(
    release_core: Path, tmp_path: Path, bases: str, read: str, expected: str, static: bool
) -> None:
    text = f"from app.store.vault import Mixed\ndef show(v: Mixed):\n    return {read}\n"
    mixed = {"kind": "opaque", "name": "Mixed", "binding": "app.store.vault:Mixed"}
    more = {"src/app/store/vault.py": MIXED.format(bases)}
    found = requires(release_core, tmp_path, static, text, store={"types": [mixed]}, more=more)
    assert (found[0], found[1]) == (expected, [])


@MODES
@pytest.mark.parametrize(
    ("header", "read", "expected"),
    [
        ('class Box(dict):\n    __slots__ = ("secret",)\n', "v.secret", "UNKNOWN"),
        ('class Box(Exception):\n    __slots__ = ("token",)\n', "v.token", "UNKNOWN"),
        ('class Box(Exception):\n    __slots__ = ("token",)\n', "v.args", "PASS"),
        ('class Box(Exception):\n    __slots__ = ("args",)\n', "v.args", "UNKNOWN"),
        (
            "def names(): return ('args',)\nclass Box(Exception):\n    __slots__ = names()\n",
            "v.args",
            "UNKNOWN",
        ),
        ("class Box(dict):\n    __slots__ = ()\n", "v.keys()", "PASS"),
        (
            "def names(): return ('secret',)\nclass Box(dict):\n    __slots__ = names()\n",
            "v.secret",
            "UNKNOWN",
        ),
    ],
)
def test_slots_on_a_class_with_a_builtin_base_hold_slot_reads(
    release_core: Path,
    tmp_path: Path,
    header: str,
    read: str,
    expected: str,
    static: bool,
) -> None:
    text = f"from app.store.vault import Box\ndef show(v: Box):\n    return {read}\n"
    box = {"kind": "opaque", "name": "Box", "binding": "app.store.vault:Box"}
    found = requires(
        release_core,
        tmp_path,
        static,
        text,
        store={"types": [box]},
        more={"src/app/store/vault.py": header},
    )
    assert (found[0], found[1]) == (expected, [])
    if expected == "UNKNOWN":
        assert [row.split()[0] for row in found[2]] == [f"{VIEW}:3"]
        assert all("the scan has no record of the member" in row for row in found[2])


@MODES
@pytest.mark.parametrize("opaque", ["Box", "Child"])
def test_subclass_inherits_slots_from_a_builtin_base_parent(
    release_core: Path, tmp_path: Path, opaque: str, static: bool
) -> None:
    vault = 'class Box(dict):\n    __slots__ = ("secret",)\nclass Child(Box):\n    pass\n'
    text = "from app.store.vault import Child\ndef show(v: Child):\n    return v.secret\n"
    ty = {"kind": "opaque", "name": opaque, "binding": f"app.store.vault:{opaque}"}
    found = requires(
        release_core,
        tmp_path,
        static,
        text,
        store={"types": [ty]},
        more={"src/app/store/vault.py": vault},
    )
    assert (found[0], found[1]) == ("UNKNOWN", [])
    assert [row.split()[0] for row in found[2]] == [f"{VIEW}:3"]
    assert all("the scan has no record of the member" in row for row in found[2])


@MODES
@pytest.mark.parametrize(
    "slots",
    ['__slots__ = ("get",)', "__slots__ = names()"],
    ids=["literal", "computed"],
)
def test_super_skips_own_slot_gap_and_fails_on_denied_base_method(
    release_core: Path, tmp_path: Path, slots: str, static: bool
) -> None:
    read = (
        "from app.store.vault import Vault\n"
        "def names(): return ('get',)\n"
        "class View(Vault):\n"
        f"    {slots}\n"
        "    def get(self): return super().get()\n"
    )
    more = {"src/app/store/vault.py": OWN.format("Vault")}
    verdict, denied, held = requires(release_core, tmp_path, static, read, store=GET, more=more)
    assert verdict == "FAIL", held
    assert denied == [("app.store.vault:planned:Vault.get", f"{VIEW}:5")]


OVERLOAD = """\
from typing import overload
@overload
def take(x: int) -> int: ...
@overload
def take(x: str) -> str: ...
def take(x): return x
def other(): return 1
"""


@MODES
@pytest.mark.parametrize("granted", [True, False])
@pytest.mark.parametrize("body", [OVERLOAD, "def take(x): return x\ndef other(): return 1\n"])
def test_an_overloaded_function_is_one_target(
    release_core: Path, tmp_path: Path, body: str, granted: bool, static: bool
) -> None:
    operations = [
        {"name": name, "binding": f"app.store.vault:{name}"} for name in ("take", "other")
    ]
    store = {**OPAQUE, "provides": [{"id": "api", "operations": operations}]}
    page = grant("store", "", through=["api.take" if granted else "api.other"])
    page = {key: value for key, value in page.items() if key != "modules"}
    verdict, denied, held = requires(
        release_core,
        tmp_path,
        static,
        "from app.store.vault import take\ndef show():\n    return take(1)\n",
        store=store,
        page=page,
        more={"src/app/store/vault.py": f"{body}class Vault:\n    code = 1\n"},
    )
    assert (verdict, held) == ("PASS" if granted else "FAIL", [])
    assert denied == ([] if granted else [("app.store.vault:take", f"{VIEW}:1")])


@MODES
@pytest.mark.parametrize(
    ("read", "expected"),
    [
        # Pyrefly decides this condition for its platform and writes no link for `name`.
        ("import os\ndef show():\n    if os.name != 'posix':\n        raise OSError\n", "PASS"),
        ("import os\ndef show():\n    return os.name\n", "PASS"),
        # The package is not installed, so Pyrefly does not know that it is a module.
        ("import plugin\ndef show():\n    return plugin.name\n", "UNKNOWN"),
        ("import plugin\ndef show():\n    return plugin.box.name\n", "UNKNOWN"),
        ("from app.page.box import box\ndef show():\n    return box.name\n", "FAIL"),
        ("import os\ndef show(os):\n    return os.name\n", "UNKNOWN"),
    ],
)
def test_an_item_of_a_library_module_is_no_member_of_a_class(
    release_core: Path, tmp_path: Path, read: str, expected: str, static: bool
) -> None:
    more = {
        "src/app/store/vault.py": "class Vault:\n    name: str = ''\n",
        "src/app/page/box.py": "from app.store.vault import Vault\nbox = Vault()\n",
    }
    found = requires(release_core, tmp_path, static, read, more=more)
    denied = [("app.store.vault:opaque:Vault.name", f"{VIEW}:3")]
    assert found[:2] == (expected, denied if expected == "FAIL" else [])
