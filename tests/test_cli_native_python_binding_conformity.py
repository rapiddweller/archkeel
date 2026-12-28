# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A type binding is not compared with the Python signatures that use it (#2679, known limit).

Consumer: `docs/known-limits.md`, "A type binding is not checked against signatures". A declared
named type in an operation signature is `Unmapped` for Python, so the rule gives UNKNOWN whatever
the binding says. The first group pins that the limit never gives PASS (the counter-examples of the
issue). The second group states the wanted behaviour as strict xfail: it flips when a check lands.
"""

import json
import shutil
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_core_only_scan import command

CODE = "from pathlib import Path\n\ndef use(path: Path) -> Path:\n    return path\n"
SAME_SPELLING = "from app.other import Path\n\ndef use(path: Path) -> Path:\n    return path\n"
UNANNOTATED = "def use(path):\n    return path\n"


@pytest.mark.parametrize("module", ["typing", "typing_extensions"])
@pytest.mark.parametrize(("head", "kind"), [("List", "list"), ("Optional", "optional")])
@pytest.mark.parametrize(
    "definition",
    ["{head} = set", "class {head}:\n    def __class_getitem__(cls, t): return str"],
)
def test_local_module_cannot_prove_a_standard_type(
    tmp_path: Path, core_binary: Path, module: str, head: str, kind: str, definition: str
) -> None:
    source = f"from {module} import {head} as Alias\ndef load() -> Alias[int]: ...\n"
    files = {f"src/{module}.py": definition.format(head=head) + "\n"}
    _check_alias(tmp_path, core_binary, source, kind, files, "UNKNOWN")


@pytest.mark.parametrize(("head", "kind"), [("List", "list"), ("Optional", "optional")])
def test_standard_type_alias_matches_the_contract(
    tmp_path: Path, core_binary: Path, head: str, kind: str
) -> None:
    source = f"from typing import {head} as Alias\ndef load() -> Alias[int]: ...\n"
    _check_alias(tmp_path, core_binary, source, kind, {}, "PASS")


def _check_alias(
    tmp_path: Path, core_binary: Path, source: str, kind: str, files: dict[str, str], expected: str
) -> None:
    operation = {
        "name": "load",
        "binding": "app.lib:load",
        "signature": {"parameters": [], "returns": {kind: "integer"}},
    }
    root = project(
        tmp_path,
        "python",
        {"src/app/__init__.py": "", "src/app/lib/__init__.py": source, **files},
        scan='language = "python"\nroots = ["src"]\nnamespace = ""\n',
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/app/lib": node("lib", provides=[{"id": "api", "operations": [operation]}])},
    )
    frame = json.loads(command(core_binary, root, "--no-init", "--json").stdout)["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame["rules"]
    if expected == "UNKNOWN":
        assert any("return `Alias[int]`" in row["reason"] for row in frame["rule_holds"]["SIG"])


@pytest.mark.parametrize(
    ("imports", "annotation", "declared"),
    [
        ("from .model import Order as O", "O", "shop.Order"),
        ("from .proxy import Order", "Order", "shop.Order"),
        ("from .model import Order", "list[Order]", {"list": "shop.Order"}),
        ("from .model import Wrong", "Wrong", "shop.Order"),
        ("from typing import Self", "Self", "shop.Order"),
        ("from pathlib import Path", "Path", "shop.Path"),
        ("from sales import Order", "Order", "shop.ExternalOrder"),
    ],
)
def test_import_path_alone_cannot_decide_identity(
    tmp_path: Path, core_binary: Path, imports: str, annotation: str, declared: str | dict
) -> None:
    types = [
        {"kind": "opaque", "name": "Order", "binding": "app.lib.model:Order"},
        {"kind": "external", "name": "Path", "reference": "pathlib:Path"},
        {"kind": "external", "name": "ExternalOrder", "reference": "sales:Order"},
    ]
    files = {
        "src/app/lib/model.py": "class Order: pass\nclass Wrong: pass\n",
        "src/app/lib/proxy.py": "from .model import Order\n",
    }
    _check_return(tmp_path, core_binary, imports, annotation, declared, "UNKNOWN", types, files)


@pytest.mark.parametrize(
    ("annotation", "declared", "expected"),
    [
        ("list", "text", "FAIL"),
        ("dict", "text", "FAIL"),
        ("list", {"list": "text"}, "UNKNOWN"),
        ("dict", {"map": ["text", "integer"]}, "UNKNOWN"),
    ],
)
def test_bare_container(
    tmp_path: Path, core_binary: Path, annotation: str, declared: str | dict, expected: str
) -> None:
    _check_return(tmp_path, core_binary, "", annotation, declared, expected, [], {})


@pytest.mark.parametrize(
    ("imports", "annotation", "declared", "expected"),
    [
        ("import builtins", "builtins.int", "integer", "PASS"),
        ("import builtins", "builtins.str", "text", "PASS"),
        ("import builtins as b", "b.str", "integer", "FAIL"),
        ("from builtins import int as I", "I", "integer", "PASS"),
    ],
)
def test_qualified_builtin(
    tmp_path: Path, core_binary: Path, imports: str, annotation: str, declared: str, expected: str
) -> None:
    _check_return(tmp_path, core_binary, imports, annotation, declared, expected, [], {})


def _check_return(
    tmp_path: Path,
    core_binary: Path,
    imports: str,
    annotation: str,
    declared: str | dict,
    expected: str,
    types: list[dict],
    files: dict[str, str],
) -> None:
    operation = {
        "name": "read",
        "binding": "app.lib:read",
        "signature": {"parameters": [], "returns": declared},
    }
    shop = node("shop", types=types, provides=[{"id": "api", "operations": [operation]}])
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": f"{imports}\n\ndef read() -> {annotation}: ...\n",
            **files,
        },
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/app/lib": shop},
    )
    frame = json.loads(command(core_binary, root, "--no-init", "--json").stdout)["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame["rules"]
    if expected == "UNKNOWN":
        assert any(f"return `{annotation}`" in row["reason"] for row in frame["rule_holds"]["SIG"])
    if expected == "FAIL":
        assert f"measured {annotation}" in str(frame["details"]["SIG"])


@pytest.mark.parametrize(
    ("statement", "expected"),
    [("del Page.read", "UNKNOWN"), ("del Page.other", "PASS"), ("seen = Page.read", "PASS")],
)
def test_missing_pyrefly_keeps_only_the_written_method_name_open(
    tmp_path: Path, release_core: Path, statement: str, expected: str
) -> None:
    core = tmp_path / release_core.name
    shutil.copy2(release_core, core)
    page = {
        "kind": "opaque",
        "name": "Page",
        "binding": "app.lib:Page",
        "methods": [{"name": "read"}],
    }
    code = "class Page:\n    def read(self): pass\n    def other(self): pass\n"
    root = project(
        tmp_path / "project",
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": f"{code}{statement}\n",
        },
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/app/lib": node("lib", types=[page])},
    )
    frame = json.loads(command(core, root, "--no-init", "--json").stdout)["frame"]
    assert "the packaged Pyrefly" in str(frame)
    assert frame["rules"]["SIG"] == ["signature_conformity", expected], frame


def _verify(core_binary: Path, tmp_path: Path, code: str, binding: str) -> tuple[int, dict]:
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": code,
            "src/app/other/__init__.py": "class Path:\n    pass\n",
        },
        rules=[rule("SIG", "signature_conformity")],
        nodes={
            "src/app/lib": node(
                "lib",
                types=[{"kind": "opaque", "name": "ProjectPath", "binding": binding}],
                provides=[
                    {
                        "id": "api",
                        "operations": [
                            {
                                "name": "use",
                                "binding": "app.lib:use",
                                "signature": {
                                    "parameters": [{"name": "path", "type": "ProjectPath"}],
                                    "returns": "ProjectPath",
                                },
                            }
                        ],
                    }
                ],
            ),
            "src/app/other": node("other"),
        },
    )
    result = command(core_binary, root, "--no-init", "--json")
    response = json.loads(result.stdout)
    assert response["outcome"] == "verdict", response
    return result.returncode, response["frame"]


@pytest.mark.parametrize(
    ("code", "binding"),
    [
        (CODE, "pathlib:Path"),
        (CODE, "pathlib:PurePosixPath"),
        (SAME_SPELLING, "pathlib:Path"),
        (UNANNOTATED, "pathlib:Path"),
    ],
)
def test_a_type_binding_never_gives_pass_while_it_is_not_compared(
    tmp_path: Path, core_binary: Path, code: str, binding: str
) -> None:
    _, frame = _verify(core_binary, tmp_path, code, binding)
    assert frame["rules"]["SIG"][1] in {"UNKNOWN", "FAIL"}, frame


@pytest.mark.xfail(strict=True, reason="#2679: a type binding is not compared with a signature")
def test_a_wrong_binding_is_a_located_fail(tmp_path: Path, core_binary: Path) -> None:
    code, frame = _verify(core_binary, tmp_path, CODE, "pathlib:PurePosixPath")
    assert code == 1 and frame["rules"]["SIG"] == ["signature_conformity", "FAIL"], frame


@pytest.mark.xfail(strict=True, reason="#2679: a type binding is not compared with a signature")
def test_a_matching_binding_is_pass(tmp_path: Path, core_binary: Path) -> None:
    code, frame = _verify(core_binary, tmp_path, CODE, "pathlib:Path")
    assert code == 0 and frame["rules"]["SIG"] == ["signature_conformity", "PASS"], frame
