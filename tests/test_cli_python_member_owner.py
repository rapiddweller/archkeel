# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4112: each class of a value counts, and a class outside the project can own the member."""

from pathlib import Path

import pytest
from test_cli_python_member_sites import GRANTED, HEAD, MODES, VIEW, requires
from test_cli_unread_members import PLANNED, RECORD

HIDDEN = """\
from typing import Callable
def run(self) -> int: return 1
class Vault:
    code: int = 1
    {}
class Below(Vault): pass
class Error(Exception):
    {}
"""
OWN = "class Own:\n    def open(self) -> int: return 2\n"


@MODES
@pytest.mark.parametrize("read", ["v.open", "v.open()"])
@pytest.mark.parametrize("value", ["Own | Vault", "Vault | Own", "Own | Below", "Error"])
@pytest.mark.parametrize(
    "field",
    [
        "open: Callable[[], int]",
        "open = run",
        "open = lambda self: 1",
        "def __init__(self): self.open = lambda: 1",
    ],
)
def test_a_field_with_a_function_counts_beside_a_method(
    release_core: Path, tmp_path: Path, field: str, value: str, read: str, static: bool
) -> None:
    """Pyrefly lists such a field as a function that no `def` writes."""
    text = f"from app.store.vault import Below, Error\n{HEAD}{OWN}"
    text += f"def show(v: {value}): return {read}\n"
    more = {"src/app/store/vault.py": HIDDEN.format(field, field)}
    error = {"kind": "opaque", "name": "Error", "binding": "app.store.vault:Error"}
    store = {"types": [RECORD, error]}
    verdict, denied, held = requires(
        release_core, tmp_path, static, text, store=store, page=GRANTED, more=more
    )
    if value == "Error" and field.startswith("open:"):
        # One class has a complete answer, also with a base outside the project.
        assert (verdict, denied) == ("FAIL", [("app.store.vault:uses:Error.open", f"{VIEW}:5")])
    else:
        assert (verdict, denied) == ("UNKNOWN", [])
        assert [row.split()[0] for row in held] == [f"{VIEW}:5"]


@MODES
@pytest.mark.parametrize(
    ("bases", "member", "expected"),
    [
        # Python takes the field of the library class. The report does not name it.
        ("Thread, Vault", "name", "UNKNOWN"),
        ("Exception, Vault", "args", "UNKNOWN"),
        # The report names the property of the library class.
        ("complex, Vault", "imag", "PASS"),
        ("Vault, Thread", "name", "FAIL"),
        ("Vault, Exception", "args", "FAIL"),
    ],
)
def test_a_library_class_before_the_restricted_class_can_own_the_member(
    release_core: Path, tmp_path: Path, bases: str, member: str, expected: str, static: bool
) -> None:
    text = f"{HEAD}from threading import Thread\nclass Child({bases}): pass\n"
    text += f"def show(v: Child): return v.{member}\n"
    more = {"src/app/store/vault.py": f"class Vault:\n    {member} = 1\n"}
    verdict, denied, held = requires(release_core, tmp_path, static, text, more=more)
    assert verdict == expected, held
    target = (f"app.store.vault:opaque:Vault.{member}", f"{VIEW}:4")
    assert denied == ([target] if expected == "FAIL" else [])
    assert [row.split()[0] for row in held] == ([f"{VIEW}:4"] if expected == "UNKNOWN" else [])


GETTER = "    @property\n    def size(self) -> int: return 1\n"
SETTER = "    @size.setter\n    def size(self, value: int) -> None: pass\n"
BRANCHES = """\
import sys
class Vault:
    if sys.argv:
        @property
        def size(self) -> int: return 1
    else:
        def size(self) -> int: return 1
"""


@pytest.mark.parametrize(
    ("vault", "expected"),
    [("class Vault:\n" + GETTER + SETTER, "FAIL"), (BRANCHES, "FAIL")],
    ids=["setter", "two branches"],
)
def test_a_member_with_two_definitions_has_one_result(
    release_core: Path, tmp_path: Path, vault: str, expected: str
) -> None:
    """The report gives the definitions in no fixed order. So one correct run proves nothing."""
    text = f"{HEAD}def show(v: Vault): return v.size\n"
    more = {"src/app/store/vault.py": vault}
    found = {
        requires(release_core, tmp_path / str(run), run % 2 == 1, text, more=more)[0]
        for run in range(20)
    }
    assert found == {expected}


@MODES
@pytest.mark.parametrize("value", ["Vault", "Own | Vault"])
@pytest.mark.parametrize("read", ["v.open", "v.open()"])
@pytest.mark.parametrize(
    "member",
    [
        "def open(self): return 1",
        "@property\n    def open(self): return lambda: 1",
        "@cached_property\n    def open(self): return lambda: 1",
        "open = abs",
    ],
)
def test_the_use_of_a_planned_member_is_denied_for_each_kind(
    release_core: Path, tmp_path: Path, member: str, read: str, value: str, static: bool
) -> None:
    text = f"{HEAD}{OWN}def show(v: {value}): return {read}\n"
    vault = f"from functools import cached_property\nclass Vault:\n    {member}\n"
    more = {"src/app/store/vault.py": vault}
    verdict, denied, held = requires(release_core, tmp_path, static, text, store=PLANNED, more=more)
    planned = [("app.store.vault:planned:Vault.open", f"{VIEW}:4")]
    if value == "Vault":
        assert (verdict, denied, held) == ("FAIL", planned, [])
    else:
        assert (verdict, denied) == ("UNKNOWN", [])
