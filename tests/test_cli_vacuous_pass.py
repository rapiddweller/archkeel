# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1048: a rule that names nothing that the scan saw never gives PASS.

Consumer: `archkeel validate` through the release core. A typo in the package of an
`external_dependency_scope` rule, a typo in the `target_symbol` of a `forbidden_dependency`
rule, and an `interface_boundary` rule without any `public` entry each left the rule with nothing
to examine, and the verdict was PASS. Each plant has a control that keeps its verdict.
"""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from pathlib import Path

import pytest
from contract_projects import PYTHON_DEFAULTS
from test_cli_native_python_imports import BASE, RULE, edit_json, project, rows, verdict

REQUESTS = {**BASE, "src/app/client.py": "import requests\n"}
YAML = {**BASE, "src/app/client.py": "import yaml\n"}
SYMBOL = {
    **BASE,
    "src/app/client.py": "from app.service import h\n",
    "src/app/service.py": "def g(): return 1\ndef h(): return 2\n",
    "src/app/other.py": "from app.service import g\n",
}


def amend(root: Path, change: Callable[[dict], None]) -> Path:
    """Change the root contract node of a built project and commit it (a clean tree)."""
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    change(contract)
    path.write_text(json.dumps(contract))
    git = ["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@t"]
    subprocess.run([*git, "commit", "-qam", "amend"], check=True)
    return root


def external(dependency: str, allowed: str = "app.service") -> dict:
    return {
        **RULE,
        "id": "R",
        "kind": "external_dependency_scope",
        "dependency": dependency,
        "allowed_sources": [allowed],
    }


def symbol(name: str) -> dict:
    return {
        **RULE,
        "id": "R",
        "kind": "forbidden_dependency",
        "source": "app.client",
        "target": "app.service",
        "target_symbol": name,
        "include_type_checking": True,
    }


def reason(result: dict) -> str:
    return str(result["frame"].get("explained"))


@pytest.mark.parametrize(
    ("files", "dependency", "word"),
    [
        (REQUESTS, "requestz", "UNKNOWN"),
        (YAML, "PyYAML", "UNKNOWN"),
        (REQUESTS, "requests", "FAIL"),
        ({**BASE}, "requests", "UNKNOWN"),
    ],
    ids=["typo", "distribution-name", "control-outside-source", "control-no-import"],
)
def test_an_external_package_that_no_import_names_is_not_pass(
    release_core: Path, tmp_path: Path, files: dict, dependency: str, word: str
) -> None:
    result = verdict(release_core, project(tmp_path, files, contract_rules=[external(dependency)]))
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "R": word,
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }
    if word == "UNKNOWN":
        assert "the named package matches no import" in str(result), result["frame"]


def test_an_external_package_that_an_allowed_source_imports_keeps_pass(
    release_core: Path, tmp_path: Path
) -> None:
    rule = external("requests", allowed="app.client")
    result = verdict(release_core, project(tmp_path, REQUESTS, contract_rules=[rule]))
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "R": "PASS",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }


@pytest.mark.parametrize(
    ("name", "word"),
    [("gg", "UNKNOWN"), ("g", "PASS")],
    ids=["typo", "control-named-by-another-source"],
)
def test_a_target_symbol_that_no_import_names_is_not_pass(
    release_core: Path, tmp_path: Path, name: str, word: str
) -> None:
    root = project(tmp_path, SYMBOL, contract_rules=[symbol(name)])
    result = verdict(release_core, root)
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "R": word,
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }
    if word == "UNKNOWN":
        assert "the target symbol is named by no import and declared in no target module" in str(
            result
        ), result["frame"]


def test_a_target_symbol_that_the_source_imports_still_fails(
    release_core: Path, tmp_path: Path
) -> None:
    files = {**SYMBOL, "src/app/client.py": "from app.service import g\n"}
    root = project(tmp_path, files, contract_rules=[symbol("g")])
    result = verdict(release_core, root)
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "R": "FAIL",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }


def test_an_interface_boundary_without_a_public_entry_fails_on_a_crossing(
    release_core: Path, tmp_path: Path
) -> None:
    rule = {**RULE, "id": "R", "kind": "interface_boundary"}
    files = {**BASE, "src/app/client.py": "import app.service\n"}
    root = project(tmp_path, files, contract_rules=[rule])
    # Control: the helper's service node publishes the module `app.service`, so the crossing passes.
    assert rows(verdict(release_core, root))["R"] == "PASS"
    edit_json(root, "src/app/service/.archkeel.json", lambda node: node.pop("modules"))
    result = verdict(release_core, root)
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "R": "FAIL",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }
