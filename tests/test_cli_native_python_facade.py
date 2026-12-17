# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An exact grant cannot supply a missing Python facade binding (#2630)."""

from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node, provides
from test_cli_native_python_imports import rows, verdict


@pytest.mark.parametrize("guarded", [False, True])
@pytest.mark.parametrize(
    ("origin", "name", "expected", "decision"),
    [
        ("class Page:\n    skip: int\n", "Page", "PASS", "covered"),
        ("def read(): pass\n", "read", "PASS", "covered"),
        ("class Other: pass\n", "Page", "UNKNOWN", "undecided"),
        ("class Page: pass\ndel Page\n", "Page", "UNKNOWN", "undecided"),
        ("", "read", "UNKNOWN", "undecided"),
        ("class Other: pass\n", "Other", "FAIL", None),
        ("class Other: pass\n", "Page, Other", "FAIL", "undecided"),
    ],
)
def test_facade_binding(
    release_core: Path,
    tmp_path: Path,
    guarded: bool,
    origin: str,
    name: str,
    expected: str,
    decision: str | None,
) -> None:
    check_facade(release_core, tmp_path, guarded, origin, name, expected, decision)


@pytest.mark.parametrize("scope", ["def helper():", "class Helper:"])
def test_local_import_preserves_package_definition(
    release_core: Path, tmp_path: Path, scope: str
) -> None:
    check_facade(
        release_core, tmp_path, False, "def read(): pass\n", "read", "PASS", "covered", scope
    )


def check_facade(
    release_core: Path,
    tmp_path: Path,
    guarded: bool,
    origin: str,
    name: str,
    expected: str,
    decision: str | None,
    scope: str | None = None,
) -> None:
    use = f"from app.lib.api import {name}\n"
    if guarded:
        use = "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    " + use
    lib = node(
        "lib",
        provides=provides({"read": "app.lib.api:read"}),
        types=[
            {
                "kind": "record",
                "name": "Page",
                "binding": "app.lib.api:Page",
                "fields": [{"name": "skip", "type": "integer"}],
            }
        ],
    )
    client = node(
        "cli",
        requires=[
            {
                "component": "lib",
                "through": ["api.read"],
                "rationale": "Read one page.",
                "uses": [{"type": "Page", "members": []}],
            }
        ],
    )
    api = f"from app.lib.data import {name}\n"
    if scope:
        api = f"def read(): pass\n{scope}\n    {api}"
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": "",
            "src/app/lib/data.py": origin,
            "src/app/lib/api/__init__.py" if scope else "src/app/lib/api.py": api,
            "src/app/cli/__init__.py": "",
            "src/app/cli/use.py": use,
        },
        rules=[rule("DEP", "complete_requires")],
        nodes={"src/app/lib": lib, "src/app/cli": client},
    )
    result = verdict(release_core, root)
    selected = name.split(", ")[0]
    accesses = result["frame"]["verification"]["access_conformance"]["items"]
    matching = [
        row["verdict"]
        for row in accesses
        if row["source_component"] == "cli" and row["observed_binding"] == f"app.lib.api:{selected}"
    ]
    assert rows(result)["DEP"] == expected
    if expected == "FAIL":
        assert any(
            row["source_component"] == "cli" and row["target"] == "app.lib.api:Other"
            for row in result["frame"]["details"]["DEP"]
        )
    if decision is not None:
        assert matching == [decision], accesses
