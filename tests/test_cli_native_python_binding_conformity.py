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


@pytest.mark.parametrize(("change", "expected"), [("", "PASS"), ("t.List = set\n", "UNKNOWN")])
def test_standard_type_requires_an_intact_binding(
    tmp_path: Path, core_binary: Path, change: str, expected: str
) -> None:
    source = f"import typing as t\n{change}from typing import List as Alias\ndef load() -> Alias[int]: ...\n"
    _check_alias(tmp_path, core_binary, source, "list", {}, expected)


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
