# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3192: publishing a type does not publish its containing module to other callers."""

from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_native_python_imports import rows, verdict

MODULE = "app.catalog.plugins"
IMPORT = "from app.catalog import plugins"


@pytest.mark.parametrize(
    ("statement", "caller", "whole", "dependency", "interface", "requires"),
    [
        (IMPORT, "components", False, True, "PASS", "PASS"),
        (IMPORT + "\nconsumed = plugins", "components", False, True, "UNKNOWN", "PASS"),
        (IMPORT, "rogue", False, True, "FAIL", "PASS"),
        ("import app.catalog.plugins as alt", "rogue", False, True, "FAIL", "PASS"),
        (IMPORT, None, False, True, "FAIL", "PASS"),
        (IMPORT, "rogue", True, True, "PASS", "PASS"),
        (IMPORT, "components", False, False, "PASS", "FAIL"),
        ("from app.catalog.plugins import Secret", "components", False, True, "FAIL", "FAIL"),
        ("from app.catalog.plugins import Allowed", None, False, True, "PASS", "PASS"),
    ],
)
def test_module_object_grant(
    release_core: Path,
    tmp_path: Path,
    statement: str,
    caller: str | None,
    whole: bool,
    dependency: bool,
    interface: str,
    requires: str,
) -> None:
    boundary = rule("BOUNDARY", "interface_boundary")
    if caller:
        boundary["module_object_grants"] = [
            {"source_module": "app.registry.components", "target_module": MODULE}
        ]
    provider = node(
        "catalog",
        types=[{"kind": "opaque", "name": "Allowed", "binding": f"{MODULE}:Allowed"}],
        **({"modules": [MODULE]} if whole else {}),
    )
    grant = {
        "component": "catalog",
        "through": [],
        "types": ["Allowed"],
        "rationale": "Read the catalogue.",
        "decided_by": "architect",
        **({"modules": [MODULE]} if dependency else {}),
    }
    files: dict[str, str | bytes] = {
        "src/app/__init__.py": "",
        "src/app/catalog/__init__.py": "",
        "src/app/catalog/plugins/__init__.py": "class Allowed: pass\nclass Secret: pass\n",
        "src/app/registry/__init__.py": "",
        "src/app/registry/components.py": "from app.catalog.plugins import Allowed\n",
    }
    files[f"src/app/registry/{caller or 'rogue'}.py"] = statement + "\n"
    root = project(
        tmp_path,
        "python",
        files,
        rules=[boundary, rule("DEP", "complete_requires")],
        nodes={
            "src/app/catalog": provider,
            "src/app/registry": node("registry", requires=[grant]),
        },
    )
    result = rows(verdict(release_core, root))
    assert result["DEP"] == requires
    assert result["BOUNDARY"] == interface
