# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3942: a property read uses the declaring class through its public alias."""

import json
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
    assert (
        held["reason"]
        == "the classes of the value are not completely known; no restricted class declares "
        "this member: "
        "`foo`: Pyrefly does not know each class of the value"
    )
    assert frame["locations"][held["evidence"][0]]["line"] == 5


@pytest.mark.parametrize(
    "source",
    [
        "def read(s): return s.create_tables",
        "from typing import Any\ndef read(s: Any): return s.create_tables",
        "import typing as t\ndef read(s: t.Any): return s.create_tables",
        "def read(s: Session, items): return [s.create_tables for s in items]",
        "def read(s: Session, items): return [s.create_tables for _, s in items]",
        "def read(s: Session, items): return [s.create_tables for [s] in items]",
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
    assert held["reason"].endswith("`create_tables`: Pyrefly does not know each class of the value")
    assert frame["locations"][held["evidence"][0]]["line"] == len(source.splitlines()) + 1


@pytest.mark.parametrize(
    "source",
    [
        "def read(s: Session | int): return s.create_tables",
        "def read(s: Session, other):\n    s.create_tables = other\n    return s.create_tables",
        "Session.create_tables = 0\ndef read(s: Session): return s.create_tables",
    ],
)
def test_declared_property_covers_the_grant(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    "provider",
    [
        "def property(fn): return 0\n" + PROVIDER,
        PROVIDER.replace("class Session:", "class Session:\n    property = staticmethod"),
        PROVIDER + "    create_tables = other\n",
        PROVIDER.replace("@property", "@other\n    @property"),
        PROVIDER + "Session.create_tables = other\n",
    ],
)
def test_a_replaced_getter_keeps_its_grant(
    release_core: Path, tmp_path: Path, provider: str
) -> None:
    """The class has the member. What it returns at run time is no part of the claim (AD-4107)."""
    root = property_project(tmp_path, "def read(s: Session): return s.create_tables", provider)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "PASS"
    assert "app.io.session:Session.create_tables" in covered_bindings(result)


@pytest.mark.parametrize(
    ("read", "provider"),
    [
        # A later value without a type: the written type stays valid.
        ("def read(s: Session, other):\n    s = other\n    return s.internal_reset", PROVIDER),
        (
            "def read(m: dict[int, Session], other):\n    m[0] = other\n"
            "    return m[0].internal_reset",
            PROVIDER,
        ),
        (
            "class Box:\n    item: Session\nBox.item = other\n"
            "def read(b: Box): return b.item.internal_reset",
            PROVIDER,
        ),
        # A replaced member or getter.
        (
            "def read(s: Session): return s.internal_reset",
            "def property(fn): return 0\n" + PROVIDER,
        ),
        (
            "def read(s: Session): return s.internal_reset",
            PROVIDER.replace("class Session:", "class Session:\n    property = staticmethod"),
        ),
        (
            "def read(s: Session): return s.internal_reset",
            PROVIDER + "    internal_reset = other\n",
        ),
        (
            "def read(s: Session): return s.internal_reset",
            PROVIDER.replace("@property", "@other\n    @property"),
        ),
        # A complete type that is not only one written name.
        ("def read(s: Session | None): return s.internal_reset", PROVIDER),
        ("def read(s: Session): return s.internal_reset()", PROVIDER),
        (
            "from typing import TypedDict\nclass Item(TypedDict): value: Session\n"
            "def read(m: Item): return m['value'].internal_reset",
            PROVIDER,
        ),
    ],
)
def test_a_member_without_a_grant_fails(
    release_core: Path, tmp_path: Path, read: str, provider: str
) -> None:
    result = verdict(release_core, property_project(tmp_path, read, provider))
    assert rows(result)["REQUIRES"] == "FAIL"
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"


def test_a_denied_write_and_read_keep_both_sites(release_core: Path, tmp_path: Path) -> None:
    source = (
        "def read(s: Session, other):\n    s.internal_reset = other\n    return s.internal_reset"
    )
    result = verdict(release_core, property_project(tmp_path, source))
    assert rows(result)["REQUIRES"] == "FAIL"
    frame = result["frame"]
    denied = sorted(
        (row["target"], frame["locations"][site]["line"])
        for row in frame["details"]["REQUIRES"]
        for site in row["evidence"]
    )
    target = "app.io.session:uses:Session.internal_reset"
    assert denied == [(target, 3), (target, 4)]


def select_static_structure(root: Path) -> None:
    contract = root / ".archkeel.json"
    document = json.loads(contract.read_text()) | {"contract_mode": "static_structure"}
    contract.write_text(json.dumps(document))


def publish(root: Path, name: str) -> None:
    """Allow the import of `name`, so only the member read can break the rule."""
    api = root / "src/app/io/api.py"
    text = api.read_text().replace("Session, Other", f"Session, Other, {name}")
    api.write_text(text.replace("['Session'", f"['Session', '{name}'"))
    for part, key in (("io", '"provides": ['), ("runtime", '"through": [')):
        contract = root / f"src/app/{part}/.archkeel.json"
        document = contract.read_text()
        assert key in document
        contract.write_text(document.replace(key, f'"modules": ["app.io.api"], {key}'))


GENERATED = """
from typing import NamedTuple, TypedDict
class Row(TypedDict):
    value: int
class Point(NamedTuple):
    value: int
class Written:
    def get(self, name): return 1
"""


@pytest.mark.parametrize(
    ("read", "denied"),
    [
        ("def read(r: Row): return r.get('value')", None),
        ("def read(r: Row): return r.update({})", None),
        ("def read(p: Point): return p._replace(value=2)", None),
        ("def read(p: Point): return p.value", "app.io.session:uses:Point.value"),
        ("def read(w: Written): return w.get('value')", "app.io.session:uses:Written.get"),
    ],
)
@pytest.mark.parametrize("static", [False, True])
def test_a_method_that_no_source_line_writes_needs_no_grant(
    release_core: Path, tmp_path: Path, read: str, denied: str | None, static: bool
) -> None:
    """Pyrefly lists the methods that a `TypedDict` or a `NamedTuple` gets from Python."""
    name = read.split(": ")[1].split(")")[0]
    root = property_project(
        tmp_path, f"from app.io.api import {name}\n{read}", PROVIDER + GENERATED
    )
    publish(root, name)
    if static:
        select_static_structure(root)
    commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == ("FAIL" if denied else "PASS")
    found = result["frame"]["details"].get("REQUIRES", [])
    assert [row["target"] for row in found] == ([denied] if denied else [])


SUBCLASS = "class Sub(Session):\n    @property\n    def create_tables(self): return 4\n"


@pytest.mark.parametrize(
    ("read", "default", "static"),
    [
        ("def read(s: Session | None): return s and s.create_tables", "PASS", "PASS"),
        ("def read(s: Session | None):\n    if s: return s.create_tables", "PASS", "PASS"),
        # Pyrefly keeps the written type of the parameter.
        (
            "def read(s: Session, other):\n    s = other\n    return s.create_tables",
            "PASS",
            "PASS",
        ),
        # The written type is `Session`. A subclass that replaces it at run time holds no rule.
        ("def read(s: Session): return s.create_tables", "PASS", "PASS"),
        (
            "from typing import TypeAlias\nRow: TypeAlias = Session\n"
            "def read(s: Row | None): return s and s.create_tables",
            "PASS",
            "PASS",
        ),
        # The grant covers the property. The call of its result names no other member.
        ("def read(s: Session): return s.create_tables()", "PASS", "PASS"),
        # The written type names the subclass, and no grant covers its member.
        ("def read(s: Session | Sub): return s.create_tables", "UNKNOWN", "UNKNOWN"),
        ("def read(s: Sub): return s.create_tables", "FAIL", "FAIL"),
    ],
)
def test_each_known_class_needs_a_grant_in_both_modes(
    release_core: Path, tmp_path: Path, read: str, default: str, static: str
) -> None:
    """AD-4112: a complete list of classes gives the same verdict in both modes."""
    source = "from app.io.api import Sub\n" + read
    root = property_project(tmp_path, source, PROVIDER + SUBCLASS)
    publish(root, "Sub")
    assert rows(verdict(release_core, root))["REQUIRES"] == default
    select_static_structure(root)
    commit_tree(root)
    assert rows(verdict(release_core, root))["REQUIRES"] == static


RESULT = """\
class Other: pass
class Hidden:
    def create_tables(self): return 3
class Session:
    @property
    def create_tables(self) -> Hidden: return Hidden()
"""


@pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])
def test_the_result_of_a_granted_property_needs_its_own_grant(
    release_core: Path, tmp_path: Path, static: bool
) -> None:
    """The grant covers `Session.create_tables`, not the same name of the class that it returns."""
    source = "def read(s: Session): return s.create_tables.create_tables()"
    root = property_project(tmp_path, source, RESULT)
    if static:
        select_static_structure(root)
        commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "FAIL"
    [denied] = result["frame"]["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Hidden.create_tables"


@pytest.mark.parametrize(("name", "expected"), [("late", "PASS"), ("other", "FAIL")])
def test_a_grant_can_name_a_field_that_only_init_sets(
    release_core: Path, tmp_path: Path, name: str, expected: str
) -> None:
    fields = "    def __init__(self): self.late = self.other = 1\n"
    source = f"def read(s: Session): return s.{name}"
    root = property_project(tmp_path, source, PROVIDER + fields)
    for part, old, new in (
        ("io", '"methods": [', '"methods": [{"name": "late"}, '),
        ("runtime", '"members": [', '"members": ["late", '),
    ):
        path = root / f"src/app/{part}/.archkeel.json"
        text = path.read_text()
        assert old in text
        path.write_text(text.replace(old, new))
    commit_tree(root)
    assert rows(verdict(release_core, root))["REQUIRES"] == expected


HIDDEN = PROVIDER + "class Hidden:\n    @property\n    def create_tables(self): return 3\n"


# The assignment breaks the written type. Pyrefly reports an error there and keeps `Session`.
ASSIGNED = [
    "def read(s: Session, other: Hidden):\n    s = other\n    return s.create_tables",
    "def read(s: Session):\n    s = Hidden()\n    return s.create_tables",
    "def make() -> Hidden: ...\ndef read(s: Session):\n    s = make()\n    return s.create_tables",
    "def read(s: Session, other: Hidden, c):\n    if c: s = other\n    return s.create_tables",
    "def read(s: Session, c):\n    if c: s = Hidden()\n    return s.create_tables",
    "def make() -> Hidden: ...\ndef read(s: Session, c):\n    if c: s = make()\n"
    "    return s.create_tables",
    "def read(m: Mapping[str, Session], other: Mapping[str, Hidden]):\n    m = other\n"
    "    return m['a'].create_tables",
    "def read(s: Session, other: Hidden):\n    s = other\n    alias = s\n"
    "    return alias.create_tables",
]
BROKEN = pytest.mark.xfail(
    strict=True, reason="AD-4112: the written type wins, also after an assignment that breaks it"
)


@pytest.mark.parametrize(
    "read",
    [
        "def read(s: Session | Hidden): return s.create_tables",
        "def read(m: Mapping[str, Session | Hidden]): return m['a'].create_tables",
        *(pytest.param(read, marks=BROKEN) for read in ASSIGNED),
        "from absent import Missing\ndef read(s: Session | Missing): return s.create_tables",
        "from absent import Missing\n"
        "def read(m: Mapping[str, Session | Missing]): return m['a'].create_tables",
        "from absent import Missing\ndef make() -> Session | Missing: ...\n"
        "def read(): return make().create_tables",
        "def read(s: 'Session | Missing'): return s.create_tables",
        "def read(s: Hidden | Session): return s.create_tables",
        "class Own:\n    def create_tables(self): pass\n"
        "def read(s: Hidden | Own): return s.create_tables",
        "def read(s: Session, other: Hidden): return (s or other).create_tables",
        "def read(s: Session, other: Hidden): return max(s, other).create_tables",
        "def read(o):\n    if isinstance(o, (Session, Hidden)):\n        return o.create_tables",
        "def read(o):\n    match o:\n        case Session() | Hidden():\n"
        "            return o.create_tables",
        "def make(c, a: Session, b: Hidden): return a if c else b\n"
        "def read(c, a: Session, b: Hidden): return make(c, a, b).create_tables",
        "class Sub(Session):\n    @property\n    def create_tables(self): return 4\n"
        "def read(s: Hidden | Sub): return s.create_tables",
        "from typing import TypeAlias\nRow: TypeAlias = Session | Hidden\n"
        "def read(s: Row | None): return s and s.create_tables",
        "from typing import TypeAlias\nRow: TypeAlias = Session | Hidden\n"
        "def read(s: Row): return s.create_tables",
        "Row = Session | Hidden\ndef read(s: Row | None): return s and s.create_tables",
        "from typing import TypeAlias\nRow: TypeAlias = Session\nRow = Hidden\n"
        "def read(s: Row | None): return s and s.create_tables",
    ],
)
@pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])
def test_written_type_without_a_grant_never_passes(
    release_core: Path, tmp_path: Path, read: str, static: bool
) -> None:
    """The grant covers `Session.create_tables`, not a member of `Hidden` or `Missing`."""
    source = "from typing import Mapping\nfrom app.io.api import Hidden\n" + read
    root = property_project(tmp_path, source, HIDDEN)
    if static:
        select_static_structure(root)
    publish(root, "Hidden")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] in {"FAIL", "UNKNOWN"}
    frame = result["frame"]
    items = frame["verification"]["access_conformance"]["items"]
    found = [row for row in items if row["verdict"] == "undecided"]
    found += frame["details"].get("REQUIRES", [])
    lines = {frame["locations"][row["evidence"][0]]["line"] for row in found}
    assert len(source.splitlines()) + 1 in lines, (found, lines)


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("class Own:\n    field: Session\ndef read(o: Own): return o.field.create_tables", "PASS"),
        ("class Own:\n    field: Session\ndef read(o: Own): return o.field.internal_reset", "FAIL"),
        (
            "class Own:\n    def __init__(self): self.n = [1]\n    def read(self): return self.n",
            "PASS",
        ),
        ("def read(s: Session): return s.field", "FAIL"),
        ("def read(s: Session): return s.late", "FAIL"),
    ],
)
def test_a_field_without_a_record_needs_a_grant_only_in_another_component(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    fields = "    field: Other\n    def __init__(self): self.late = [1]\n"
    result = verdict(release_core, property_project(tmp_path, source, PROVIDER + fields))
    assert rows(result)["REQUIRES"] == expected


@pytest.mark.parametrize(
    ("field", "expected"),
    [
        ("create_tables: Path", "PASS"),
        ("create_tables: Path = Path()", "PASS"),
        ("create_tables: 'Path | None' = None", "PASS"),
        ("path: Path", "FAIL"),
        ("path: Path = Path()", "FAIL"),
        # Only the type checker lists `ClassVar`, a second binding and a conditional field.
        ("path: ClassVar[Path] = Path()", "FAIL"),
        ("path: Path\n    path = 1", "FAIL"),
        ("if len('a'):\n        path: Path", "FAIL"),
    ],
)
def test_annotated_field_with_an_open_type_needs_a_grant(
    release_core: Path, tmp_path: Path, field: str, expected: str
) -> None:
    """AD-748: the record states that the field exists. The grant names `create_tables`."""
    provider = (
        "from pathlib import Path\nfrom typing import ClassVar\n"
        f"class Other: pass\nclass Session:\n    {field}\n"
    )
    name = "create_tables" if "create_tables" in field else "path"
    source = f"def read(s: Session): return s.{name}"
    result = verdict(release_core, property_project(tmp_path, source, provider))
    assert rows(result)["REQUIRES"] == expected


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


def test_escaped_enum_keeps_the_written_members(release_core: Path, tmp_path: Path) -> None:
    """The call of unknown code stays open. The written member read is still checked."""
    source = "def leak(f): return f(Session)\n" + READ_ENUM
    result = verdict(release_core, property_project(tmp_path, source, ENUM_PROVIDER))
    assert rows(result)["REQUIRES"] == "FAIL"
    frame = result["frame"]
    [denied] = frame["details"]["REQUIRES"]
    assert denied["target"] == "app.io.session:uses:Session.internal_reset"
    held = [
        row
        for row in frame["verification"]["access_conformance"]["items"]
        if row["verdict"] == "undecided"
    ]
    assert {frame["locations"][row["evidence"][0]]["line"] for row in held} == {2}
