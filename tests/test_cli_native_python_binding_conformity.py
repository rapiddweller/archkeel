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


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        (
            "from abc import ABCMeta\n" + COUNT.replace("Counter:", "Counter(metaclass=ABCMeta):"),
            {"PASS", "UNKNOWN"},
        ),
        (
            "class Meta(type): pass\n" + COUNT.replace("Counter:", "Counter(metaclass=Meta):"),
            {"PASS", "UNKNOWN"},
        ),
        (
            "from functools import total_ordering\n"
            + COUNT
            + "    def __lt__(self, other): return False\n\n"
            + "Counter = total_ordering(Counter)\n",
            {"PASS", "UNKNOWN"},
        ),
        ("import os\nif os.getenv('ENABLE'):\n" + indent(COUNT, "    "), {"PASS", "UNKNOWN"}),
        (
            "try:\n    class Counter:\n        def count(self) -> int: return 1\n"
            "except ImportError:\n    pass\n",
            {"PASS", "UNKNOWN"},
        ),
        (COUNT.replace("Counter", "Other"), {"FAIL"}),
        (COUNT + "\nclass Counter:\n    pass\n", {"FAIL", "UNKNOWN"}),
    ],
    ids=["abcmeta", "metaclass", "rebound", "if", "try", "absent", "last-class-has-no-method"],
)
def test_class_conformity_reads_the_last_written_class(
    tmp_path: Path, release_core: Path, source: str, expected: set[str]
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
    assert response["frame"]["rules"]["SIG"][1] in expected, response
