# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4555: `complete_requires` is UNKNOWN when the scan did not check the member reads (#3219)."""

import json
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project, rule
from contract_tree import node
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
# One name for a module and a function, and a read outside a function: Model refuses the table.
CLOCK = "def tick() -> int:\n    return 1\n\n\nNAME = tick.__name__\n"
REFUSED = "the symbol facts are not consistent: an ambiguous source scope has no definition id"
UNCHECKED = "the member reads of the Python code were not checked: "


def grant(component: str, module: str, **fields: Any) -> dict[str, Any]:
    return {
        "component": component,
        "rationale": "Use it.",
        "through": [],
        "modules": [module],
        "decided_by": "architect",
        **fields,
    }


def tools(function: str, folder: str = "src/app/tools") -> dict[str, str]:
    """An unrelated package. The function name `clock` is also the name of its module."""
    return {
        f"{folder}/__init__.py": f"def {function}() -> int:\n    return 1\n",
        f"{folder}/clock.py": CLOCK,
    }


def scan(
    core: Path,
    root: Path,
    files: dict[str, str],
    nodes: dict[str, dict[str, Any]],
    language: str = "python",
    config: str | None = None,
    *flags: str,
) -> tuple[str, str]:
    """The verdict of REQUIRES, and every reason that holds a rule."""
    project(root, language, files, rules=RULES, nodes=nodes, scan=config)
    frame = json.loads(command(core, root, "--json", *flags).stdout)["frame"]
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
@pytest.mark.parametrize(("function", "expected"), [("clock", "UNKNOWN"), ("watch", "FAIL")])
def test_a_forbidden_member_read_is_never_a_pass(
    release_core: Path, tmp_path: Path, case: str, function: str, expected: str
) -> None:
    verdict, reasons = python(release_core, tmp_path, function, **RESTRICTED[case])
    assert verdict == expected, reasons
    assert (UNCHECKED in reasons and REFUSED in reasons) == (expected == "UNKNOWN"), reasons


@pytest.mark.parametrize("function", ["clock", "watch"])
def test_a_contract_without_a_restricted_member_stays_pass(
    release_core: Path, tmp_path: Path, function: str
) -> None:
    for store in ({}, {"types": [RECORD]}):
        root = tmp_path / str(len(store))
        assert python(release_core, root, function, store=store)[0] == "PASS"


def test_a_proven_violation_stays_fail_beside_a_refused_table(
    release_core: Path, tmp_path: Path
) -> None:
    more = {"src/app/tools/use.py": "from app.store.vault import Vault as Vault\n"}
    nodes = {"src/app/tools": node("tools")}
    assert python(release_core, tmp_path, "clock", more=more, nodes=nodes)[0] == "FAIL"


@pytest.mark.parametrize(
    ("function", "read", "expected"),
    [("clock", True, "UNKNOWN"), ("watch", True, "PASS"), ("watch", False, "FAIL")],
)
def test_a_required_use_is_missing_only_when_the_reads_were_checked(
    release_core: Path, tmp_path: Path, function: str, read: bool, expected: str
) -> None:
    page = node(
        "page",
        requires=[
            grant("store", "app.store.vault", obligation="required"),
            grant("middle", "app.middle.door"),
        ],
    )
    case = RESTRICTED["no-grant"]
    text = case["read"] if read else case["read"].replace("vault.code", "1")
    nodes = {**case["nodes"], "src/app/page": page}
    found = python(release_core, tmp_path, function, store={}, read=text, more=MIDDLE, nodes=nodes)
    assert found[0] == expected, found


@pytest.mark.parametrize(("exclude", "expected"), [(False, "UNKNOWN"), (True, "FAIL")])
def test_a_scanned_test_file_can_refuse_the_table(
    release_core: Path, tmp_path: Path, exclude: bool, expected: str
) -> None:
    files = {
        **{f"src/app/{name}__init__.py": "" for name in ("", "store/", "page/")},
        "src/app/store/vault.py": VAULT,
        "src/app/page/view.py": READ,
        **{
            name.replace("clock.py", "test_clock.py"): text
            for name, text in tools("test_clock", "src/app/tests").items()
        },
    }
    nodes = {
        "src/app/store": node("store", modules=["app.store.vault"], **OPAQUE),
        "src/app/page": node("page", requires=[grant("store", "app.store.vault")]),
    }
    config = 'language = "python"\nroots = ["src"]\nnamespace = "app"\n'
    config += f"exclude_test_sources = {str(exclude).lower()}\n"
    assert scan(release_core, tmp_path, files, nodes, config=config)[0] == expected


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


@pytest.mark.xfail(strict=True, reason="#3220: the TypeScript collector records no member read")
def test_a_typescript_read_of_an_opaque_type_is_no_pass(release_core: Path, tmp_path: Path) -> None:
    files = {
        "src/store/vault.ts": "export class Vault {\n  code: number = 7;\n}\n",
        "src/page/view.ts": (
            'import { Vault } from "../store/vault";\n\n'
            "export function show(vault: Vault): number {\n  return vault.code;\n}\n"
        ),
    }
    module = "app.src.store.vault_x2e_ts"
    opaque = {"types": [{"kind": "opaque", "name": "Vault", "binding": f"{module}:Vault"}]}
    nodes = {
        "src/store": node("store", modules=[module], **opaque),
        "src/page": node("page", requires=[grant("store", module)]),
    }
    assert scan(release_core, tmp_path, files, nodes, "typescript")[0] != "PASS"


@pytest.mark.parametrize(
    ("function", "restricted", "expected"),
    [("clock", "python", "UNKNOWN"), ("watch", "python", "FAIL"), ("clock", "web", "PASS")],
)
def test_a_refused_python_table_holds_only_a_restriction_of_the_python_part(
    release_core: Path, tmp_path: Path, function: str, restricted: str, expected: str
) -> None:
    door = "web.web.src.door.door_x2e_ts"
    files = {
        **{f"src/app/{name}__init__.py": "" for name in ("", "store/", "page/")},
        "src/app/store/vault.py": VAULT,
        "src/app/page/view.py": READ,
        **tools(function),
        "web/archkeel.toml": (
            '[scan]\nlanguage = "typescript"\nroots = ["web/src"]\nnamespace = "web"\n'
        ),
        "web/package.json": '{"name": "web", "version": "1.0.0"}\n',
        "web/tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["src"]}\n',
        "web/src/door/door.ts": "export class Door {\n  key: number = 1;\n}\n",
        "web/src/room/room.ts": "export const size: number = 1;\n",
    }
    web = {"types": [{"kind": "opaque", "name": "Door", "binding": f"{door}:Door"}]}
    nodes = {
        "src/app/store": node(
            "store", modules=["app.store.vault"], **(OPAQUE if restricted == "python" else {})
        ),
        "src/app/page": node("page", requires=[grant("store", "app.store.vault")]),
        "web/src/door": node("door", modules=[door], **(web if restricted == "web" else {})),
        "web/src/room": node("room"),
    }
    flags = ("--system", "--config", "archkeel.toml")
    found = scan(release_core, tmp_path, files, nodes, "python", None, *flags)
    assert found[0] == expected, found
