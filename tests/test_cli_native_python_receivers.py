# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Member grant decisions at the exact receiver site (AD-3522)."""

from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import covered_bindings, rows, session_project, verdict


def last_call_undecided(result: dict[str, Any], source: str) -> bool:
    frame = result["frame"]
    locations = frame["locations"]
    lines = source.splitlines()
    receiver = lines[-1].removeprefix("    return ")
    column = lines[-1].index(receiver)
    return any(
        item["verdict"] == "undecided"
        and item["fact_id"]
        and any(
            locations[ev]["path"] == "src/app/runtime/__init__.py"
            and locations[ev]["line"] == len(lines)
            and locations[ev]["column"] == column
            for ev in item["evidence"]
        )
        for item in frame["verification"]["access_conformance"]["items"]
    )


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("return session.create_tables()", "PASS"),
        ("return session.internal_reset()", "FAIL"),
        ("local = Local()\n    return session.create_tables()", "PASS"),
        ("local = Local()\n    return local.create_tables()", "PASS"),
        (
            "local = Local()\n"
            "    local.__dict__[other] = session.create_tables\n"
            "    return local.create_tables()",
            "PASS",
        ),
        ("Session.create_tables = other\n    return session.create_tables()", "PASS"),
        ("session.__class__ = other\n    return session.create_tables()", "UNKNOWN"),
        (
            "alias = session\n    alias.create_tables = other\n    return session.create_tables()",
            "PASS",
        ),
        (
            "alias: Session = session\n"
            "    alias.create_tables = other\n"
            "    return session.create_tables()",
            "PASS",
        ),
        (
            "first = second = session\n"
            "    second.create_tables = other\n"
            "    return session.create_tables()",
            "PASS",
        ),
        (
            "import builtins\n"
            "    builtins.setattr(session, 'create_tables', other)\n"
            "    return session.create_tables()",
            "PASS",
        ),
        (
            "from builtins import setattr as alter\n"
            "    alter(session, 'create_tables', other)\n"
            "    return session.create_tables()",
            "PASS",
        ),
        ("session.other = other\n    return session.create_tables()", "UNKNOWN"),
        ("setattr(session, 'create_tables', other)\n    return session.create_tables()", "PASS"),
        ("session.create_tables = other\n    return session.create_tables()", "PASS"),
        ("delattr(session, 'create_tables')\n    return session.create_tables()", "PASS"),
        ("local = Local()\n    other(local)\n    return local.create_tables()", "UNKNOWN"),
        (
            "local = Local()\n    change = lambda: other(local)\n"
            "    change()\n    return local.create_tables()",
            "UNKNOWN",
        ),
        (
            "local = Local()\n    def change(): other(local)\n"
            "    change()\n    return local.create_tables()",
            "UNKNOWN",
        ),
        (
            "local = Local()\n    alias = local\n"
            "    other(alias)\n    return local.create_tables()",
            "UNKNOWN",
        ),
        ("local = Local()\n    other([local])\n    return local.create_tables()", "UNKNOWN"),
        (
            "alias = Local\n    other(cls=alias)\n"
            "    local = Local()\n    return local.create_tables()",
            "UNKNOWN",
        ),
        ("other(cls=Local)\n    local = Local()\n    return local.create_tables()", "UNKNOWN"),
    ],
)
def test_member_access_uses_the_declared_receiver(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    source = (
        "from app.io.api import Session\nclass Local:\n    def create_tables(self): pass\n"
        f"def use(session: Session, other):\n    {body}\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    # An open call or member write does not hold the final call.
    assert rows(result)["REQUIRES"] == expected
    assert not last_call_undecided(result, source)


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("return other.create_tables()", "UNKNOWN"),
        # The written type of the parameter decides, also after the assignment.
        ("session = other\n    return session.create_tables()", "PASS"),
    ],
)
def test_a_receiver_needs_a_written_or_inferred_type(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    source = (
        "from app.io.api import Session\nclass Local:\n    def create_tables(self): pass\n"
        f"def use(session: Session, other):\n    {body}\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == expected
    assert last_call_undecided(result, source) == (expected == "UNKNOWN")


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("Local.__new__ = lambda cls: Session()\nlocal = Local()", "PASS"),
        ("setattr(Local, '__new__', lambda cls: Session())\nlocal = Local()", "PASS"),
        (
            "import builtins\n"
            "builtins.setattr(Local, '__new__', lambda cls: Session())\n"
            "local = Local()",
            "PASS",
        ),
        (
            "from builtins import setattr as alter\n"
            "alter(Local, '__new__', lambda cls: Session())\n"
            "local = Local()",
            "PASS",
        ),
        (
            "from builtins import setattr as alter\n"
            "local = Local()\n"
            "alter(local, '__class__', Session)",
            "PASS",
        ),
        ("local = Local()\nlocal.__class__ = Session", "PASS"),
        ("local = Local()\nalias = local\nalias.__class__ = Session", "PASS"),
        ("local = Local()\nLocal.internal_reset = Session.internal_reset", "FAIL"),
        ("local = Local()\nLocal.reset = Session.internal_reset", "FAIL"),
    ],
)
def test_mutation_keeps_the_declared_local_call(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    prefix = "from app.io.api import Session\nclass Local:\n    def internal_reset(self): pass\n"
    source = prefix + body + "\nlocal.internal_reset()\n"
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == expected
    if expected == "FAIL":
        assert "Session.internal_reset" in str(result["frame"]["details"]["REQUIRES"])
    assert not last_call_undecided(result, source)


@pytest.mark.parametrize(
    ("prefix", "suffix"),
    [
        ("", "alias = Session\nalias.internal_reset = lambda self: None"),
        ("def replace(cls): return type('Other', (), {})\n@replace\n", ""),
    ],
)
def test_replaced_method_keeps_its_written_target(
    release_core: Path, tmp_path: Path, prefix: str, suffix: str
) -> None:
    source = (
        "from app.io.api import Session\nclass Local: pass\nLocal.reset = Session.internal_reset\n"
    )
    root = session_project(tmp_path, source)
    provider = root / "src/app/io/session.py"
    original = provider.read_text()
    changed = original.replace("class Session:", prefix + "class Session:")
    provider.write_text(changed + suffix + "\n")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "FAIL"
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"


@pytest.mark.parametrize(
    "change",
    [
        "p = Session(); p.__class__.create_tables = lambda self: 8",
        "p = Session(); type(p).create_tables = lambda self: 4",
        "import builtins\nbuiltins.type(Session()).create_tables = lambda self: 5",
        "T = type\nT(Session()).create_tables = lambda self: 92",
        "from builtins import type as T\nT(Session()).create_tables = lambda self: 93",
        "def T(p): return p.__class__\nT(Session()).create_tables = lambda self: 94",
        "def T(p): return type(p)\nT(Session()).create_tables = lambda self: 95",
        "def project(_, *, p): return type(p)\n"
        "alias = project(None, p=Session())\nalias.create_tables = lambda self: 96",
        "alias = type(Session()); alias.create_tables = lambda self: 9",
        "def make(): return Session()\nalias = type(make()); alias.create_tables = lambda self: 6",
        "from unittest.mock import patch\n"
        "p = Session(); patch.object(type(p), 'create_tables', lambda self: 6).start()",
    ],
)
def test_class_projection_keeps_the_granted_read(
    release_core: Path, tmp_path: Path, change: str
) -> None:
    source = (
        "from app.io.api import Session\nclass Local: pass\nLocal.reset = Session.create_tables\n"
    )
    root = session_project(tmp_path, source)
    provider = root / "src/app/io/session.py"
    provider.write_text(provider.read_text() + change + "\n")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "PASS"
    frame = result["frame"]
    [read] = [
        item
        for item in frame["verification"]["access_conformance"]["items"]
        if any(
            frame["locations"][ev]["path"] == "src/app/runtime/__init__.py"
            and frame["locations"][ev]["line"] == 3
            and frame["locations"][ev]["column"] == len("Local.reset = ")
            for ev in item["evidence"]
        )
    ]
    assert read["verdict"] == "covered"
    assert read["observed_binding"] == "app.io.session:Session.create_tables"


@pytest.mark.parametrize(
    "change",
    [
        "patch.object(project(Session()), 'create_tables', lambda self: 6).start()",
        (
            "member = 'create_tables'\n"
            "patch.object(project(Session()), member, lambda self: 6).start()"
        ),
        (
            "alias = project(Session())\n"
            "patch.object(alias, 'create_tables', lambda self: 6).start()"
        ),
        (
            "alias = project(Session())\n"
            "member = 'create_tables'\n"
            "patch.object(attribute=member, target=alias, new=lambda self: 6).start()"
        ),
        (
            "patch.object(project(Session()), 'internal_reset', lambda self: 6).start()\n"
            "print('create_tables', 1)"
        ),
        (
            "print(project(Session()))\n"
            "patch.object(project(Other()), 'create_tables', lambda self: 6, create=True).start()"
        ),
    ],
)
def test_projected_class_patch_at_an_annotated_call(
    release_core: Path, tmp_path: Path, change: str
) -> None:
    source = (
        "from app.io.api import Session\n"
        "def use(session: Session):\n    return session.create_tables()\n"
    )
    root = session_project(tmp_path, source)
    provider = root / "src/app/io/session.py"
    with provider.open("a") as out:
        out.write(f"from unittest.mock import patch\ndef project(p): return type(p)\n{change}\n")
    compile(provider.read_text(), str(provider), "exec")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    "body",
    [
        (
            "local = Local()\n"
            "    replace(local, '__class__', Session)\n"
            "    return local.internal_reset()"
        ),
        "replace(session, 'create_tables', other)\n    return session.create_tables()",
    ],
)
def test_reexported_writer_keeps_the_receiver(
    release_core: Path, tmp_path: Path, body: str
) -> None:
    source = (
        "from app.io.api import Session\nfrom app.runtime.helpers import alter as replace\n"
        "class Local:\n    def internal_reset(self): pass\n"
        f"def use(session: Session, other):\n    {body}\n"
    )
    root = session_project(tmp_path, source)
    (root / "src/app/runtime/helpers.py").write_text("from builtins import setattr as alter\n")
    result = verdict(release_core, root)
    assert not last_call_undecided(result, source)
    assert rows(result)["REQUIRES"] == "PASS"


@pytest.mark.parametrize(
    ("definition", "expected"),
    [
        ("def use(unused=mutate(Local)):", "UNKNOWN"),
        ("mutate(globals()['Local'])\ndef use():", "PASS"),
        ("mutate(locals().get('Local'))\ndef use():", "PASS"),
        ("mutate(vars()['Local'])\ndef use():", "PASS"),
        ("alias = globals\nmutate(alias()['Local'])\ndef use():", "UNKNOWN"),
        ("vars(mutate(Local))['internal_reset']\ndef use():", "PASS"),
        ("vars(mutate(Local)).get('internal_reset')\ndef use():", "PASS"),
        ("mutate(Local).__dict__['internal_reset']\ndef use():", "PASS"),
        ("@mutate(Local)\ndef configure(): pass\ndef use():", "UNKNOWN"),
        ("def configure(): mutate(Local)\ndef use():", "PASS"),
        ("class Config:\n    setting = mutate(Local)\ndef use():", "UNKNOWN"),
    ],
)
def test_class_escape_outside_function_keeps_the_local_call(
    release_core: Path, tmp_path: Path, definition: str, expected: str
) -> None:
    source = (
        "from external import mutate\n"
        "class Local:\n    def internal_reset(self): pass\n"
        f"{definition}\n    local = Local()\n    return local.internal_reset()\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == expected
    assert not last_call_undecided(result, source)


def test_function_namespace_keeps_the_local_call(release_core: Path, tmp_path: Path) -> None:
    source = (
        "from external import mutate\n"
        "class Local:\n    def internal_reset(self): pass\n"
        "def use():\n    local = Local()\n    return local.internal_reset()\n"
    )
    module = source + "mutate(use.__globals__['Local'])\n"
    result = verdict(release_core, session_project(tmp_path, module))
    assert rows(result)["REQUIRES"] == "PASS"
    assert not last_call_undecided(result, source)


@pytest.mark.parametrize(
    ("method", "call"),
    [
        ("def method(self, callback): callback(type(self))", "local.method(callback)"),
        ("def method(self, unused): return 1", "local.method(callback(local))"),
        ("def method(self, unused): return 1", "local.method(unused=callback(local))"),
    ],
)
def test_previous_call_keeps_the_local_call(
    release_core: Path, tmp_path: Path, method: str, call: str
) -> None:
    source = (
        f"class Local:\n    {method}\ndef use(callback):\n    local = Local()\n    return {call}\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "UNKNOWN"  # The call of the unknown code is open.
    assert not last_call_undecided(result, source)


def test_method_escape_keeps_the_next_local_call(release_core: Path, tmp_path: Path) -> None:
    source = (
        "class Local:\n    def internal_reset(self): pass\n"
        "    def change(self, callback): callback(self)\n"
        "def use(other):\n    local = Local()\n    local.change(other)\n"
        "    return local.internal_reset()\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "UNKNOWN"  # The call of the unknown code is open.
    assert not last_call_undecided(result, source)


def test_qualified_receiver(release_core: Path, tmp_path: Path) -> None:
    code = "import app.io.api as api\ndef f(s: api.Session): return s.create_tables()\n"
    root = session_project(tmp_path, code)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "FAIL"  # No grant for the entire module.
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
