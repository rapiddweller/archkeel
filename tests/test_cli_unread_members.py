# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4555: `complete_requires` is UNKNOWN when the scan did not check the member reads (#3219)."""

import json
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project, rule
from contract_tree import node, write_tree
from corpus_support import commit_tree
from test_cli_core_only_scan import command

RULES = [rule("REQUIRES", "complete_requires")]
VAULT = "class Vault:\n    code: int = 7\n\n    def open(self) -> int:\n        return 1\n"
READ = (
    "from app.store.vault import Vault\n\n\ndef show(vault: Vault) -> int:\n    return vault.code\n"
)
OPAQUE = {"types": [{"kind": "opaque", "name": "Vault", "binding": "app.store.vault:Vault"}]}
RECORD = {
    "kind": "record",
    "name": "Vault",
    "binding": "app.store.vault:Vault",
    "fields": [{"name": "code", "type": "integer"}],
}
# One full name for a module and a function (`clock`), and a read outside a function.
CLOCK = "def tick() -> int:\n    return 1\n\n\nNAME = tick.__name__\n"


def grant(component: str, module: str, **fields: Any) -> dict[str, Any]:
    return {
        "component": component,
        "rationale": "Use it.",
        "through": [],
        "modules": [module],
        "decided_by": "architect",
        **fields,
    }


def tools(function: str) -> dict[str, str]:
    """An unrelated package. The function name `clock` is also the name of its module."""
    return {
        "src/app/tools/__init__.py": f"def {function}() -> int:\n    return 1\n",
        "src/app/tools/clock.py": CLOCK,
    }


def scan(
    core: Path,
    root: Path,
    files: dict[str, str],
    nodes: dict[str, dict[str, Any]],
    language: str = "python",
) -> tuple[str, str]:
    """The verdict of REQUIRES, and every reason that holds a rule."""
    project(root, language, files, rules=RULES, nodes=nodes)
    frame = json.loads(command(core, root, "--json").stdout)["frame"]
    return frame["rules"]["REQUIRES"][1], json.dumps(frame["explained"])


def python(
    core: Path,
    root: Path,
    function: str,
    *,
    store: dict[str, Any] = OPAQUE,
    page: dict[str, Any] | None = None,
    read: str = READ,
    more: dict[str, str] | None = None,
    nodes: dict[str, dict[str, Any]] | None = None,
) -> tuple[str, str]:
    files = {
        **{f"src/app/{name}__init__.py": "" for name in ("", "store/", "page/")},
        "src/app/store/vault.py": VAULT,
        "src/app/page/view.py": read,
        **tools(function),
        **(more or {}),
    }
    page = page or grant("store", "app.store.vault")
    found = {
        "src/app/store": node("store", modules=["app.store.vault"], **store),
        "src/app/page": node("page", requires=[page]),
        **(nodes or {}),
    }
    return scan(core, root, files, found)


PLANNED = {
    "provides": [
        {
            "id": "api",
            "operations": [
                {"name": "open", "binding": "app.store.vault.Vault:open", "lifecycle": "planned"}
            ],
        }
    ]
}
MAKE = {
    "types": [RECORD],
    "provides": [
        {
            "id": "api",
            "operations": [
                {
                    "name": "make",
                    "binding": "app.store.vault:make",
                    "signature": {"parameters": [], "returns": "Vault"},
                }
            ],
        }
    ],
}
MIDDLE = {
    "src/app/middle/__init__.py": "",
    "src/app/middle/door.py": "from app.store.vault import Vault as Vault\n",
}
RESTRICTED = {
    "opaque": {},
    "projection": {
        "store": {
            "types": [{k: v for k, v in RECORD.items() if k != "fields"} | {"projection": []}]
        }
    },
    "planned-method": {"store": PLANNED, "read": READ.replace("vault.code", "vault.open()")},
    # The signature of the granted operation names the record, but grants none of its fields.
    "signature": {
        "store": MAKE,
        "page": {
            k: v for k, v in grant("store", "", through=["api.make"]).items() if k != "modules"
        },
        "read": READ.replace("import Vault", "import Vault, make"),
        "more": {
            "src/app/store/vault.py": f"{VAULT}\n\ndef make() -> Vault:\n    return Vault()\n"
        },
    },
    # The value comes through a third component, and the reader has no grant to the owner.
    "no-grant": {
        "page": grant("middle", "app.middle.door"),
        "read": READ.replace("app.store.vault", "app.middle.door"),
        "more": MIDDLE,
        "nodes": {
            "src/app/middle": node(
                "middle", modules=["app.middle.door"], requires=[grant("store", "app.store.vault")]
            )
        },
    },
}


@pytest.mark.parametrize("case", RESTRICTED)
@pytest.mark.parametrize("function", ["clock", "watch"])
def test_a_shared_name_does_not_hide_a_forbidden_member_read(
    release_core: Path, tmp_path: Path, case: str, function: str
) -> None:
    verdict, reasons = python(release_core, tmp_path, function, **RESTRICTED[case])
    assert verdict == "FAIL", reasons


@pytest.mark.parametrize("store", [{}, {"types": [RECORD]}], ids=["plain", "record"])
def test_a_contract_without_a_restricted_member_stays_pass(
    release_core: Path, tmp_path: Path, store: dict[str, Any]
) -> None:
    assert python(release_core, tmp_path, "clock", store=store)[0] == "PASS"


@pytest.mark.parametrize(
    ("read", "expected"),
    [(RESTRICTED["no-grant"]["read"], "PASS"), ("X = 1\n", "FAIL")],
    ids=["read through a re-export", "no use"],
)
def test_a_required_use_can_go_through_a_re_export(
    release_core: Path, tmp_path: Path, read: str, expected: str
) -> None:
    page = node(
        "page",
        requires=[
            grant("store", "app.store.vault", obligation="required"),
            grant("middle", "app.middle.door"),
        ],
    )
    nodes = {**RESTRICTED["no-grant"]["nodes"], "src/app/page": page}
    found = python(release_core, tmp_path, "clock", store={}, read=read, more=MIDDLE, nodes=nodes)
    assert found[0] == expected, found


def in_static_structure(core: Path, root: Path) -> tuple[str, str]:
    """The verdict and the reasons of the same project in `static_structure`."""
    path = root / ".archkeel.json"
    path.write_text(
        json.dumps({**json.loads(path.read_text()), "contract_mode": "static_structure"})
    )
    commit_tree(root)
    frame = json.loads(command(core, root, "--json").stdout)["frame"]
    return frame["rules"]["REQUIRES"][1], json.dumps(frame["explained"])


HEAD = "from typing import Any\nfrom app.store.vault import Vault as Vault, make\n\n\n"
RECEIVERS = {
    "untyped": ("def show(vault):\n    return vault.code\n", "UNKNOWN"),
    "any": ("def show(vault: Any) -> int:\n    return vault.code\n", "UNKNOWN"),
    "typed": ("def show(vault: Vault) -> int:\n    return vault.code\n", "FAIL"),
    "made": ("def show() -> int:\n    return make().code\n", "FAIL"),
}


@pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])
@pytest.mark.parametrize("receiver", RECEIVERS)
def test_a_read_from_a_value_without_a_known_type(
    release_core: Path, tmp_path: Path, receiver: str, static: bool
) -> None:
    """AD-4112: a restricted class declares the member, so both modes give UNKNOWN."""
    text, expected = RECEIVERS[receiver]
    more = {"src/app/store/vault.py": f"{VAULT}\n\ndef make() -> Vault:\n    return Vault()\n"}
    verdict, reasons = python(release_core, tmp_path, "watch", read=HEAD + text, more=more)
    if static:
        verdict, reasons = in_static_structure(release_core, tmp_path)
    unknown = expected == "UNKNOWN"
    assert verdict == expected, reasons
    assert ("write the type of the value" in reasons) == unknown, reasons
    shown = command(release_core, tmp_path, "--text").stdout
    first = "1 · first at src/app/page/view.py:6:11 · the classes of the value"
    assert (first in shown) == unknown, shown


@pytest.mark.parametrize(
    ("field", "expected", "text"),
    [
        ("def __init__(self): self.note = 1", "FAIL", ""),
        ("note: Other", "FAIL", ""),
        ("note: int = len('a')", "FAIL", ""),
    ],
)
def test_a_named_member_of_an_opaque_type_never_passes(
    release_core: Path, tmp_path: Path, field: str, expected: str, text: str
) -> None:
    """The contract has an `opaque` type and no grant with `uses` (#3221)."""
    vault = f"class Other: pass\nclass Vault:\n    {field}\n"
    read = READ.replace("vault.code", "vault.note")
    more = {"src/app/store/vault.py": vault}
    verdict, reasons = python(release_core, tmp_path, "watch", read=read, more=more)
    assert verdict == expected, reasons
    assert text in reasons


# No line of a class body declares `late`, `base` and `cached` as a plain field or method.
LATE = """\
from functools import cached_property


class Plain:
    def __init__(self) -> None:
        self.free = 1


class Base:
    def __init__(self) -> None:
        self.base = 1


class Vault(Base):
    def __init__(self) -> None:
        super().__init__()
        self.late = 1

    @cached_property
    def cached(self) -> int:
        return 1

    @property
    def inner(self) -> "Vault":
        return self
"""


@pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])
@pytest.mark.parametrize(
    ("value", "read", "expected"),
    [
        ("vault", "vault.late", "UNKNOWN"),
        ("vault", "vault.cached", "UNKNOWN"),
        ("vault: Vault", "vault.late", "FAIL"),
        ("vault: Vault", "vault.cached", "FAIL"),
        # `Base` declares the member and is opaque too.
        ("vault: Vault", "vault.base", "FAIL"),
        ("vault", "vault.base", "UNKNOWN"),
        # The class `Plain` has no restricted member, so its name restricts nothing.
        ("vault", "vault.free", "PASS"),
    ],
)
def test_a_field_that_only_code_sets_is_a_member(
    release_core: Path, tmp_path: Path, value: str, read: str, expected: str, static: bool
) -> None:
    """AD-4112: the type checker lists the members that have no declaration."""
    base = {"kind": "opaque", "name": "Base", "binding": "app.store.vault:Base"}
    source = (
        f"from app.store.vault import Vault as Vault\n\n\ndef show({value}):\n    return {read}\n"
    )
    verdict, reasons = python(
        release_core,
        tmp_path,
        "watch",
        store={"types": [*OPAQUE["types"], base]},
        read=source,
        more={"src/app/store/vault.py": LATE},
    )
    if static:
        verdict, reasons = in_static_structure(release_core, tmp_path)
    assert verdict == expected, reasons
    if verdict == "UNKNOWN":
        shown = command(release_core, tmp_path, "--text").stdout
        assert "first at src/app/page/view.py:5:11" in shown, shown


@pytest.mark.skipif(sys.platform == "win32", reason="the logging wrapper is a shell script")
@pytest.mark.parametrize(
    ("store", "obligation", "reports"),
    [(OPAQUE, None, 1), (PLANNED, None, 1), ({}, None, 0), ({}, "required", 0)],
    ids=["opaque", "planned method", "plain", "required"],
)
def test_only_a_restricted_member_starts_the_type_report(
    release_core: Path, tmp_path: Path, store: dict[str, Any], obligation: str | None, reports: int
) -> None:
    """The contract, not the code, decides if the second Pyrefly process runs."""
    core = tmp_path / "bin" / release_core.name
    core.parent.mkdir()
    shutil.copy(release_core, core)
    log = tmp_path / "starts.txt"
    pyrefly = core.with_name("pyrefly")
    real = release_core.resolve().with_name("pyrefly")
    pyrefly.write_text(f'#!/bin/sh\necho "$@" >> "{log}"\nexec "{real}" "$@"\n')
    pyrefly.chmod(0o755)
    page = grant("store", "app.store.vault", **({"obligation": obligation} if obligation else {}))
    python(core, tmp_path / "project", "watch", store=store, page=page)
    starts = log.read_text().splitlines()
    assert sum("--report-scip" in row for row in starts) == 1, starts
    assert sum("--report-pysa " in row for row in starts) == reports, starts


CLASH = "def clock() -> int:\n    return 1\n\n\ndef show() -> int:\n    return clock()\n"
TWICE = "import sys\n\nif sys.argv:\n\n    def clock() -> int:\n        return 1\n\nelse:\n\n"
TWICE += "    def clock() -> int:\n        return 2\n\n\ndef show() -> int:\n    return clock()\n"
CALLS = {
    # The call target is the function. The module `app.page.clock` has the same name.
    "shared name": ("X = 1\n", CLASH, ("PASS", "PASS")),
    "two functions": ("X = 1\n", TWICE, ("PASS", "PASS")),
    "module attribute": (
        "import app.store.vault as box\n\n\n"
        "def show(vault: box.Vault) -> int:\n    return vault.code\n",
        CLASH,
        ("FAIL", "FAIL"),
    ),
    # Known limit: the call facts do not say that `callback()` calls no member.
    "callback": (
        "from typing import Callable\n\nfrom app.store.vault import Vault as Vault\n\n\n"
        "def run(callback: Callable[[], int]) -> int:\n    return callback()\n",
        "",
        ("UNKNOWN", "PASS"),
    ),
    "callback result": (
        "from typing import Callable\n\nfrom app.store.vault import Vault as Vault\n\n\n"
        "def run(callback: Callable[[], Vault]) -> int:\n    return callback().code\n",
        "",
        # The annotation names `Vault`, and no grant covers `code`.
        ("FAIL", "FAIL"),
    ),
}


@pytest.mark.parametrize("static", [False, True], ids=["default", "static_structure"])
@pytest.mark.parametrize("case", CALLS)
def test_a_call_holds_the_rule_only_without_a_known_target(
    release_core: Path, tmp_path: Path, case: str, static: bool
) -> None:
    read, package, expected = CALLS[case]
    more = {"src/app/page/__init__.py": package, "src/app/page/clock.py": "Y = 1\n"}
    verdict, reasons = python(release_core, tmp_path, "watch", read=read, more=more)
    if static:
        verdict, reasons = in_static_structure(release_core, tmp_path)
    assert verdict == expected[static], reasons
    asks = "for a call of a member, write the type of its value" in reasons
    assert asks == (verdict == "UNKNOWN"), reasons


def test_an_unknown_read_without_a_grant_to_a_restricted_member_stays_pass(
    release_core: Path, tmp_path: Path
) -> None:
    nodes = {
        "src/app/plain": node("plain", modules=["app.plain.data"]),
        "src/app/reader": node("reader", requires=[grant("plain", "app.plain.data")]),
    }
    more = {
        "src/app/plain/__init__.py": "",
        "src/app/plain/data.py": "SIZE: int = 1\n",
        "src/app/reader/__init__.py": "",
        "src/app/reader/use.py": (
            "from app.plain.data import SIZE as SIZE\n\n\ndef show(item):\n    return item.code\n"
        ),
    }
    found = python(release_core, tmp_path, "watch", read="X = 1\n", more=more, nodes=nodes)
    assert found[0] == "PASS", found


def test_a_dart_call_of_a_planned_method_is_unknown(release_core: Path, tmp_path: Path) -> None:
    files = {
        "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.4.0\n",
        "lib/store/vault.dart": "class Vault {\n  int open() => 1;\n}\n",
        "lib/page/view.dart": (
            "import 'package:shop/store/vault.dart';\n\nint show(Vault v) => v.open();\n"
        ),
    }
    planned = json.loads(json.dumps(PLANNED).replace("app.", "shop."))
    for name, store, expected in (("planned", planned, "UNKNOWN"), ("plain", {}, "PASS")):
        nodes = {
            "lib/store": node("store", modules=["shop.store.vault"], **store),
            "lib/page": node("page", requires=[grant("store", "shop.store.vault")]),
        }
        found = scan(release_core, tmp_path / name, files, nodes, "dart")
        assert found[0] == expected, found
        assert ("review these reads by hand" in found[1]) == (expected == "UNKNOWN"), found


def test_a_component_alone_in_its_language_has_no_reader(
    release_core: Path, tmp_path: Path
) -> None:
    """Python code reads no Dart member, so the missing Dart table changes no verdict."""
    planned = json.loads(json.dumps(PLANNED).replace("app.", "shop."))
    nodes = {
        "lib/store": node("store", modules=["shop.store.vault"], **planned),
        "page": node("page"),
    }
    write_tree(tmp_path, node("app", rules=RULES), nodes)
    scan_of = '[scan]\nlanguage = "{}"\nroots = ["{}"]\nnamespace = "{}"\n'
    for name, text in {
        "README.md": "# Fixture\n",
        "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.4.0\n",
        "lib/archkeel.toml": scan_of.format("dart", "lib", "shop"),
        "lib/store/vault.dart": "class Vault {\n  int open() => 1;\n}\n",
        "page/archkeel.toml": scan_of.format("python", "page", "page"),
        "page/view.py": "X = 1\n",
    }.items():
        (tmp_path / name).write_text(text)
    commit_tree(tmp_path)
    done = command(release_core, tmp_path, "--system", "--json")
    frame = json.loads(done.stdout).get("frame")
    assert frame, done.stdout
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]


@pytest.mark.parametrize(
    ("member", "body", "restricted", "granted", "expected"),
    [
        ("code: number = 7;", "return vault.code;", True, True, "UNKNOWN"),
        ("set code(value: number) {}", "vault.code = 9;", True, True, "UNKNOWN"),
        ("code: number = 7;", "vault.code = 9;", True, True, "UNKNOWN"),
        ("code: number = 7;", "return vault.code;", False, True, "PASS"),
        ("code: number = 7;", "return vault.code;", True, False, "FAIL"),
    ],
)
def test_typescript_member_evidence(
    release_core: Path,
    tmp_path: Path,
    member: str,
    body: str,
    restricted: bool,
    granted: bool,
    expected: str,
) -> None:
    files = {
        "src/store/vault.ts": f"export class Vault {{ {member} }}\n",
        "src/page/view.ts": (
            'import { Vault } from "../store/vault";\n'
            f"export function use(vault: Vault) {{ {body} }}\n"
        ),
    }
    module = "app.src.store.vault_x2e_ts"
    opaque = {"types": [{"kind": "opaque", "name": "Vault", "binding": f"{module}:Vault"}]}
    nodes = {
        "src/store": node("store", modules=[module], **(opaque if restricted else {})),
        "src/page": node("page", requires=[grant("store", module)]) if granted else node("page"),
    }
    status, reasons = scan(release_core, tmp_path, files, nodes, "typescript")
    assert status == expected, reasons
    if expected == "UNKNOWN":
        assert "collector records no member read" in reasons


def test_typescript_required_grant_without_an_observed_use(
    release_core: Path, tmp_path: Path
) -> None:
    module = "app.src.store.vault_x2e_ts"
    files = {
        "src/store/vault.ts": "export class Vault { code = 7; }\n",
        "src/page/view.ts": "export const title = 1;\n",
    }
    nodes = {
        "src/store": node("store", modules=[module]),
        "src/page": node("page", requires=[grant("store", module, obligation="required")]),
    }
    status, reasons = scan(release_core, tmp_path, files, nodes, "typescript")
    assert status == "UNKNOWN", reasons
    assert "collector records no member read" in reasons
