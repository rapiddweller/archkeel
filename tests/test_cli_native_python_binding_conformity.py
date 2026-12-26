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
from textwrap import indent

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_core_only_scan import command

CODE = "from pathlib import Path\n\ndef use(path: Path) -> Path:\n    return path\n"
SAME_SPELLING = "from app.other import Path\n\ndef use(path: Path) -> Path:\n    return path\n"
UNANNOTATED = "def use(path):\n    return path\n"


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


COUNT = "class Counter:\n    def count(self) -> int:\n        return 1\n"
TEXT = "class Counter:\n    def count(self) -> str:\n        return ''\n"
IF = "import os\nif os.getenv('ENABLE'):\n"


def _either(first: str, second: str) -> str:
    return IF + indent(first, "    ") + "else:\n" + indent(second, "    ")


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        pytest.param(COUNT, "PASS", id="plain"),
        pytest.param(TEXT, "FAIL", id="plain-breaks"),
        pytest.param(COUNT.replace("Counter", "Other"), "FAIL", id="absent"),
        pytest.param(
            "from abc import ABCMeta\n" + COUNT.replace("Counter:", "Counter(metaclass=ABCMeta):"),
            "UNKNOWN",
            id="abcmeta",
        ),
        pytest.param(
            "class Meta(type): pass\n" + COUNT.replace("Counter:", "Counter(metaclass=Meta):"),
            "UNKNOWN",
            id="metaclass",
        ),
        pytest.param(
            "from functools import total_ordering\n"
            + COUNT
            + "    def __lt__(self, other): return False\n\n"
            + "Counter = total_ordering(Counter)\n",
            "UNKNOWN",
            id="rebound-by-call",
        ),
        pytest.param(COUNT + "Counter = 0\n", "UNKNOWN", id="rebound-to-value"),
        pytest.param(IF + indent(COUNT, "    "), "UNKNOWN", id="if"),
        pytest.param(
            "try:\n" + indent(COUNT, "    ") + "except ImportError:\n    pass\n",
            "UNKNOWN",
            id="try",
        ),
        pytest.param("from os import *\n" + COUNT, "UNKNOWN", id="star-import"),
        # A later class that agrees must not hide a written class that breaks the signature.
        pytest.param(_either(TEXT, COUNT), "UNKNOWN", id="first-branch-breaks"),
        pytest.param(_either(COUNT, TEXT), "UNKNOWN", id="last-branch-breaks"),
        pytest.param(TEXT + COUNT, "UNKNOWN", id="first-of-two-breaks"),
        pytest.param(COUNT + "class Counter:\n    pass\n", "UNKNOWN", id="last-has-no-method"),
    ],
)
def test_a_written_class_without_a_proven_binding_is_unknown(
    tmp_path: Path, release_core: Path, source: str, expected: str
) -> None:
    root = project(
        tmp_path,
        "python",
        {"src/app/__init__.py": "", "src/app/lib/__init__.py": source},
        rules=[rule("SIG", "signature_conformity")],
        nodes={
            "src/app/lib": node(
                "lib",
                types=[
                    {
                        "kind": "opaque",
                        "name": "Counter",
                        "binding": "app.lib:Counter",
                        "methods": [
                            {
                                "name": "count",
                                "binding": "app.lib.Counter:count",
                                "signature": {"parameters": [], "returns": "integer"},
                            },
                        ],
                    }
                ],
            ),
        },
    )
    response = json.loads(command(release_core, root, "--no-init", "--json").stdout)
    assert response["outcome"] == "verdict", response
    assert response["frame"]["rules"]["SIG"][1] == expected, response


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        (COUNT, "PASS"),
        ("from enum import Enum\nclass Counter(Enum):\n    A = 1\n", "FAIL"),
        (
            "from enum import Enum, EnumMeta\nclass Meta(EnumMeta): pass\n"
            "class Counter(Enum, metaclass=Meta):\n    A = 1\n",
            "UNKNOWN",
        ),
        (IF + indent(COUNT, "    "), "UNKNOWN"),
        (COUNT + "Counter = 0\n", "UNKNOWN"),
    ],
    ids=["plain", "enum", "enum-with-metaclass", "if", "rebound-to-value"],
)
def test_a_record_kind_needs_a_proven_class(
    tmp_path: Path, release_core: Path, source: str, expected: str
) -> None:
    record = {"kind": "record", "name": "Counter", "binding": "app.lib:Counter", "projection": []}
    root = project(
        tmp_path,
        "python",
        {"src/app/__init__.py": "", "src/app/lib/__init__.py": source},
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/app/lib": node("lib", types=[record])},
    )
    response = json.loads(command(release_core, root, "--no-init", "--json").stdout)
    assert response["frame"]["rules"]["SIG"][1] == expected, response
