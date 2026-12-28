# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A mapping lookup identifies the class that declares the member."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import covered_bindings, rows, session_project, verdict
from test_cli_python_property_access import property_project


def test_mapping_escape_explains_only_its_own_access(release_core: Path, tmp_path: Path) -> None:
    source = """from collections.abc import Mapping
field("profile", (str, Mapping))
def read(items: Mapping[str, Session], other):
    return items["key"].create_tables, other.internal_reset"""
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "UNKNOWN"
    verification = result["frame"]["verification"]
    category = (
        "the classes of the value are not completely known, and a restricted class declares this "
        "member; write the type of the value"
    )
    sites = [
        row for row in verification["access_conformance"]["items"] if row["verdict"] == "undecided"
    ]
    [held] = [
        row
        for row in sites
        if row["reason"]
        == f"{category}: `internal_reset`: Pyrefly does not know each class of the value"
    ]
    assert result["frame"]["locations"][held["evidence"][0]]["line"] == 5
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [group] = [row for row in verification["access_causes"] if row["example"]["reason"] == category]
    assert group["count"] == 1


@pytest.mark.parametrize("condition", ["if", "elif", "while"])
@pytest.mark.parametrize("escape", ["", "other(value)", "other(value.__dict__)"])
def test_mapping_field_in_a_loop_condition(
    release_core: Path, tmp_path: Path, escape: str, condition: str
) -> None:
    source = f"""from typing import Mapping
def check(items: Mapping[str, Session], keys: list[str], other):
    for key in keys:
        value = items[key]
        {escape}
        rows = value.create_tables if key else None
        if rows != value.create_tables:
            other(f"limit: {{value.create_tables}}")
        {condition} value.internal_reset:
            return rows"""
    result = verdict(release_core, property_project(tmp_path, source))
    frame = result["frame"]
    assert rows(result)["REQUIRES"] == "FAIL"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [denied] = frame["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"
    assert frame["locations"][denied["evidence"][0]]["line"] == 10


@pytest.mark.parametrize(
    ("write", "receiver"),
    [
        ("v.create_tables = other", "v"),
        ("for v in m.values(): v.create_tables = other", "m[0]"),
        ("for _, v in m.items(): v.create_tables = other", "m.get(0)"),
        ("for v in m.values(): v.create_tables = other\n    s = m[0]", "s"),
    ],
)
def test_instance_write_keeps_the_declared_methods(
    release_core: Path, tmp_path: Path, write: str, receiver: str
) -> None:
    source = (
        "from app.io.api import Session\n"
        "def read(m: dict[int, Session], v: Session, other):\n"
        f"    {write}\n"
        f"    return {receiver}.create_tables, {receiver}.internal_reset\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    frame = result["frame"]
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [denied] = frame["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"


def test_second_view_keeps_the_unwritten_grant(release_core: Path, tmp_path: Path) -> None:
    source = (
        "from app.io.api import Session\n"
        "def read(m: dict[int, Session], other):\n"
        "    for v in m.values(): v.internal_reset = other\n"
        "    return [s.create_tables for _, s in m.items()]\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "FAIL"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    frame = result["frame"]
    [denied] = frame["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"
    assert frame["locations"][denied["evidence"][0]]["line"] == 3


@pytest.mark.parametrize(
    ("write", "expected"),
    [
        ("m[0].create_tables = other", "PASS"),
        ("m.get(0).create_tables = other", "PASS"),
        ("v = m[0]\n    v.create_tables = other", "PASS"),
        ("v = m.get(0)\n    v.create_tables = other", "PASS"),
        ("for v in m.values(): v.create_tables = other", "PASS"),
        ("for _, v in m.items(): v.create_tables = other", "PASS"),
        ("for v in m.values(): del v.create_tables", "PASS"),
        ("for v in m.values(): v.__class__ = other", "UNKNOWN"),
        ("for _, v in m.items(): v.__dict__ = other", "UNKNOWN"),
        ("m[0] = other", "PASS"),
        ("for m[0] in [other]: pass", "PASS"),
        ("m[0].__dict__['create_tables'] = other", "UNKNOWN"),
        ("a = [v.__dict__ for v in m.values()]\n    a[0]['create_tables'] = other", "UNKNOWN"),
        ("other(m)", "UNKNOWN"),
        ("for v in m.values(): other(v)", "UNKNOWN"),
        ("def change(): m[0] = other\n    change()", "PASS"),
        ("m.update({0: other})", "PASS"),
        ("alias = m\n    alias.setdefault(0, other)", "PASS"),
    ],
)
def test_mapped_instance_write_keeps_the_next_lookup(
    release_core: Path, tmp_path: Path, write: str, expected: str
) -> None:
    source = (
        "from app.io.api import Session\n"
        "def read(m: dict[int, Session], other):\n"
        f"    {write}\n"
        "    return m[0].create_tables\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    # An open call or member access does not hold the final lookup.
    assert rows(result)["REQUIRES"] == expected
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


def test_unrelated_mapping_write_keeps_the_grant(release_core: Path, tmp_path: Path) -> None:
    source = (
        "from app.io.api import Session\n"
        "def read(m: dict[int, Session], other):\n"
        "    other[0] = None\n"
        "    return m[0].create_tables\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


def test_alias_write_keeps_a_granted_method(release_core: Path, tmp_path: Path) -> None:
    source = (
        "from app.io.api import Session, Session as Alias\n"
        "Alias.create_tables = other\n"
        "def read(m: dict[str, Session], k): return m[k].create_tables\n"
    )
    result = verdict(release_core, session_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    "read",
    [
        "return s.run",
        "return m[k].run",
        "return m.get(k).run",
        "for v in m.values(): return v.run",
        "for _, v in m.items(): return v.run",
    ],
)
def test_replaced_value_method_keeps_its_written_target(
    release_core: Path, tmp_path: Path, read: str
) -> None:
    source = (
        "from typing import Mapping\n"
        "def read(m: Mapping[str, Session], s: Session, k, other):\n"
        "    Session.run = other\n"
        f"    {read}"
    )
    provider = "class Session:\n    def run(self): pass\n    def create_tables(self): pass\n"
    result = verdict(release_core, property_project(tmp_path, source, provider))
    assert rows(result)["REQUIRES"] == "FAIL"
    frame = result["frame"]
    target = "app.io.session:uses:Session.run"
    assert sorted(
        (frame["locations"][denied["evidence"][0]]["line"], denied["target"])
        for denied in frame["details"]["REQUIRES"]
    ) == [(4, target), (5, target)]


def test_mapping_comprehensions_use_the_value(release_core: Path, tmp_path: Path) -> None:
    source = (
        "from collections.abc import Mapping as Table\n"
        "def read(m: Table[str, Session], k):\n"
        "    a = [s.create_tables for _, s in m.items()]\n"
        "    b = [s.create_tables for s in m.values()]\n"
        "    return a, b, m[k].create_tables"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    ("annotation", "lookup"),
    [
        ("Mapping[str, Session]", "for k in keys:\n        s = m[k]\n        return"),
        ("dict[str, Session]", "s = m[k]\n    return"),
        ("abc.MutableMapping[str, Session]", "s = m.get(k)\n    if s is not None: return"),
        ("abc.Mapping[str, Session]", "for s in m.values(): return"),
        ("MutableMapping[str, Session]", "for k, s in m.items(): return"),
    ],
)
def test_mapping_value_checks_both_grants(
    release_core: Path, tmp_path: Path, annotation: str, lookup: str
) -> None:
    source = (
        "import collections.abc as abc\n"
        "from typing import Mapping, MutableMapping\n"
        f"def read(m: {annotation}, keys, k):\n"
        f"    {lookup} s.create_tables, s.internal_reset"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "FAIL"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"


@pytest.mark.parametrize(
    "source",
    [
        "def read(m: Mapping[str, Any]): return m[0].create_tables",
        "def read(m: Mapping[str, Missing]): return m[0].create_tables",
        "def read(m: Mapping[str, Any]): return [s.create_tables for _, s in m.items()]",
        "def read(m: Mapping[str, Session], other):\n    s = m[0]\n    s = other\n"
        "    return s.create_tables",
        "class Custom(Mapping[str, Session]):\n    def __getitem__(self, k): return other\n"
        "def read(m: Custom): return m[0].create_tables",
        "Mapping = other\ndef read(m: Mapping[str, Session]): return m[0].create_tables",
        "dict = other\ndef read(m: dict[str, Session]): return m[0].create_tables",
        "def read(m: dict[str, Session], other): return m.get(0, other).create_tables",
        "def read(m: dict[str, Session], args): return m.get(*args).create_tables",
        "def read(m: dict[str, Session], other):\n    for _, s in m.items():\n"
        "        s = other\n        return s.create_tables",
    ],
)
def test_unproven_mapping_value_keeps_the_site(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    client = "from typing import Any, Mapping, TypedDict\n" + source
    result = verdict(release_core, property_project(tmp_path, client))
    frame = result["frame"]
    assert rows(result)["REQUIRES"] == "UNKNOWN"
    [held] = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if row["verdict"] == "undecided" and row["fact_id"].startswith("SITE-")
    ]
    assert held["reason"].endswith("`create_tables`: Pyrefly does not know each class of the value")
    assert frame["locations"][held["evidence"][0]]["line"] == len(client.splitlines()) + 1


@pytest.mark.parametrize(
    "source",
    [
        "def read(m: dict[str, Session]): return [s.create_tables for s in m]",
        "def read(m: dict[str, Session]): return [s.create_tables for s, _ in m.items()]",
        "def read(*s: Session): return s.create_tables",
        "def read(**s: Session): return s.internal_reset",
        "def read(*s: Session): return s.create_tables()",
        "def read(**s: Session): return s.internal_reset()",
    ],
)
def test_a_value_of_a_standard_class_needs_no_grant(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    """The key is a `str`, and the parameter is a `tuple` or a `dict`, so no `Session` is read."""
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" not in covered_bindings(result)


@pytest.mark.parametrize(
    "source",
    [
        "def read(m: Mapping[str, Session | int]): return m[0].create_tables",
        "def read(m: Mapping[str, Session], keys):\n    for k in keys:\n        s = m[k]\n"
        "    return s.create_tables",
        "def read(m: Mapping[str, Session], x):\n    m.__class__ = x\n"
        "    return m[0].create_tables",
        "def read(m: Mapping[str, Session], x):\n    setattr(m, '__class__', x)\n"
        "    return m[0].create_tables",
        "def read(m: Mapping[str, Session], key, x):\n    setattr(m, key, x)\n"
        "    return m[0].create_tables",
        "class Record(TypedDict): item: Session\n"
        "def read(m: Record): return m['item'].create_tables",
        "def read(m: Mapping[str, Session], other):\n    m = other\n    return m[0].create_tables",
        "def read(m: Mapping[str, Session]):\n    del m\n    return m[0].create_tables",
    ],
)
def test_declared_mapping_value_covers_the_grant(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    client = "from typing import Mapping, TypedDict\n" + source
    result = verdict(release_core, property_project(tmp_path, client))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    ("method", "read"),
    [
        ("get", "m.get(0).create_tables"),
        ("values", "[s.create_tables for s in m.values()]"),
        ("items", "[s.create_tables for _, s in m.items()]"),
        ("__getitem__", "m[0].create_tables"),
    ],
)
def test_mapping_owner_write_keeps_the_value(
    release_core: Path, tmp_path: Path, method: str, read: str
) -> None:
    source = (
        "from collections.abc import Mapping as Table\n"
        "from typing import MutableMapping\n"
        f"Table.{method} = lambda *args: None\n"
        f"def read(m: MutableMapping[int, Session]): return {read}"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
