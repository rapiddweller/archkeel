# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3942: a property read uses the declaring class through its public alias."""

from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_native_python_imports import covered_bindings, rows, session_project, verdict

PROVIDER = """\
class Other: pass
class Session:
    @property
    def create_tables(self): return 1
    @property
    def internal_reset(self): return 2
"""


def property_project(root: Path, source: str, provider: str = PROVIDER) -> Path:
    client = "from app.io.api import Session\n" + source + "\n"
    compile(client, "runtime.py", "exec")
    compile(provider, "session.py", "exec")
    project = session_project(root, client)
    (project / "src/app/io/session.py").write_text(provider)
    commit_tree(project)
    return project


def test_property_read_checks_the_grant(release_core: Path, tmp_path: Path) -> None:
    source = "def read(s: Session): return s.create_tables, s.internal_reset"
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "FAIL"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"
    assert denied["evidence"]


def test_local_reads_need_no_foreign_grant(release_core: Path, tmp_path: Path) -> None:
    source = (
        "class Local:\n"
        "    @property\n"
        "    def internal_reset(self): return 1\n"
        "    def read(self, session: Session):\n"
        "        items = []\n"
        "        return items.append, self.internal_reset, session.create_tables"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    ("annotation", "operation", "read"),
    [
        ("list[Any]", "items.append(1)", "[item.foo for item in items]"),
        ("dict[str, Any]", "value = items.get('key')", "value.foo"),
    ],
)
def test_any_hides_the_value_but_not_the_container(
    release_core: Path, tmp_path: Path, annotation: str, operation: str, read: str
) -> None:
    source = (
        "from typing import Any\n"
        f"def read(items: {annotation}):\n"
        f"    {operation}\n"
        f"    return {read}"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    frame = result["frame"]
    [held] = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if row["verdict"] == "undecided"
    ]
    detail = "container element" if annotation == "list[Any]" else "mapping value"
    assert (
        held["reason"]
        == f"unresolved member reference cannot verify grant.uses: {detail} type is not proven"
    )
    assert frame["locations"][held["evidence"][0]]["line"] == 5


@pytest.mark.parametrize(
    "source",
    [
        "def read(s): return s.create_tables",
        "from typing import Any\ndef read(s: Any): return s.create_tables",
        "import typing as t\ndef read(s: t.Any): return s.create_tables",
        "def read(s: Session | int): return s.create_tables",
        "def read(s: Session, other):\n    s = other\n    return s.create_tables",
        "def read(s: Session): return s.create_tables()",
        "def read(s: Session, items): return [s.create_tables for s in items]",
        "def read(s: Session, items): return [s.create_tables for _, s in items]",
        "def read(s: Session, items): return [s.create_tables for [s] in items]",
        "def read(s: Session, other):\n    s.create_tables = other\n    return s.create_tables",
        "Session.create_tables = 0\ndef read(s: Session): return s.create_tables",
    ],
)
def test_unproven_property_keeps_the_site(release_core: Path, tmp_path: Path, source: str) -> None:
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "UNKNOWN"
    frame = result["frame"]
    [held] = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if row["verdict"] == "undecided" and row["fact_id"].startswith("SITE-")
    ]
    category, detail = held["reason"].split(": ", 1)
    assert category.endswith("cannot verify grant.uses") and detail
    assert frame["locations"][held["evidence"][0]]["line"] == len(source.splitlines()) + 1


@pytest.mark.parametrize(
    "provider",
    [
        "def property(fn): return 0\n" + PROVIDER,
        PROVIDER.replace("class Session:", "class Session:\n    property = staticmethod"),
        PROVIDER + "    create_tables = other\n",
        PROVIDER + "Session.create_tables = other\n",
        PROVIDER.replace("@property", "@other\n    @property"),
    ],
)
def test_replaced_getter_is_not_evidence(release_core: Path, tmp_path: Path, provider: str) -> None:
    root = property_project(tmp_path, "def read(s: Session): return s.create_tables", provider)
    assert rows(verdict(release_core, root))["REQUIRES"] == "UNKNOWN"


ENUM_PROVIDER = """\
from enum import Enum
class Other: pass
class Session(Enum):
    create_tables = 1
    internal_reset = 2
"""
READ_ENUM = "def read(): return Session.create_tables, Session.internal_reset"


def test_enum_member_read_checks_the_grant(release_core: Path, tmp_path: Path) -> None:
    result = verdict(release_core, property_project(tmp_path, READ_ENUM, ENUM_PROVIDER))
    assert rows(result)["REQUIRES"] == "FAIL"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"


def test_projected_enum_keeps_the_cause_on_each_row(release_core: Path, tmp_path: Path) -> None:
    """AD-4141: a written enum member does not prove a stable class after a projection."""
    source = "def leak(f): return f(Session)\n" + READ_ENUM
    result = verdict(release_core, property_project(tmp_path, source, ENUM_PROVIDER))
    assert rows(result)["REQUIRES"] == "UNKNOWN"
    frame = result["frame"]
    assert frame["details"].get("REQUIRES", []) == []
    held = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if row["verdict"] == "undecided" and frame["locations"][row["evidence"][0]]["line"] == 3
    ]
    # Each read holds its own row and the class reference row at the same site.
    columns = sorted(frame["locations"][row["evidence"][0]]["column"] for row in held)
    assert columns == [19, 19, 42, 42]
    assert {row["target_component"] for row in held} == {"", "io"}
    assert {row["reason"] for row in held} == {
        "unresolved member reference cannot verify grant.uses: "
        "a class projection prevents proof of a stable class binding"
    }
