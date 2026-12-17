# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Python import edge cases: stdlib minors, external scope, guards, stubs and literal calls."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from contract_projects import PYTHON_DEFAULTS
from contract_tree import node
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_native_python_imports import BASE, RULE, edit_json, project, rows, rules, verdict


@pytest.mark.parametrize("crosses", [False, True])
def test_a_warning_on_a_granted_pair_is_only_an_observation(
    release_core: Path, tmp_path: Path, crosses: bool
) -> None:
    files = {**BASE, "src/app/client.py": "import app.service\n" if crosses else ""}
    forbid, *checks = rules()
    checks.append({**RULE, "id": "REQ", "kind": "complete_requires"})
    root = project(tmp_path, files, contract_rules=checks)
    subprocess.run([sys.executable, "-B", "-c", "import app.client"], cwd=root / "src", check=True)
    before = verdict(release_core, root)
    warning = {**forbid, "effect": "warn"}
    edit_json(root, ".archkeel.json", lambda doc: doc["rules"].append(warning))
    after = verdict(release_core, root)
    assert after["status"] == before["status"] == "PASS"
    assert after["exit_code"] == before["exit_code"] == 0
    assert rows(after) == rows(before) and not after["frame"]["gaps"]
    group = after["frame"]["engineering"]["FORBID"]
    assert group["complete"] and group["effect"] == "warn"
    assert len(group["sites"]) == (1 if crosses else 0)

    edit_json(root, ".archkeel.json", lambda doc: doc["rules"][-1].update(effect="enforce"))
    enforced = verdict(release_core, root)
    assert enforced["status"] == ("FAIL" if crosses else "UNKNOWN")
    assert enforced["exit_code"] == (1 if crosses else 3)
    assert "closed_world.observed_forbidden" in {gap["kind"] for gap in enforced["frame"]["gaps"]}
    if crosses:
        assert enforced["frame"]["details"]["FORBID"] == group["sites"]


@pytest.mark.parametrize(
    ("source", "target", "expected"),
    [
        ("import json\n", "3.11", "PASS"),
        ("import requests\n", "3.11", "FAIL"),
        ("import distutils\n", "3.11", "PASS"),
        ("import distutils\n", "3.12", "FAIL"),
        ("import _interpreters\n", "3.12", "FAIL"),
        ("import _interpreters\n", "3.13", "PASS"),
        ("import compression\n", "3.13", "FAIL"),
        ("import compression\n", "3.14", "PASS"),
        ("import requests\n", "3.14", "FAIL"),
    ],
)
def test_a_standard_name_must_be_standard_in_the_target_minor(
    release_core: Path, tmp_path: Path, source: str, target: str, expected: str
) -> None:
    files = {**BASE, "src/app/client.py": source}
    root = project(tmp_path, files)
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + f'python = "{target}"\n')
    result = verdict(release_core, root)
    assert rows(result)["EXTERNAL"] == expected, result


@pytest.mark.parametrize(
    ("dependency", "source"),
    [
        ("requests", "import requests.adapters\n"),
        ("google.cloud", "from google.cloud import storage\n"),
    ],
)
def test_an_external_dependency_matches_by_module_scope(
    release_core: Path, tmp_path: Path, dependency: str, source: str
) -> None:
    rule = {
        **RULE,
        "id": "SCOPE",
        "kind": "external_dependency_scope",
        "dependency": dependency,
        "allowed_sources": ["app.service"],
    }
    files = {**BASE, "src/app/client.py": source}
    result = verdict(release_core, project(tmp_path, files, contract_rules=[rule]))
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "SCOPE": "FAIL",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }, result


@pytest.mark.parametrize(
    "source",
    [
        "TYPE_CHECKING = False\nif TYPE_CHECKING:\n    import app.service\n",
        "from config import TYPE_CHECKING\nif TYPE_CHECKING:\n    import app.service\n",
        "from typing import TYPE_CHECKING\nif not TYPE_CHECKING:\n    import app.service\n",
        (
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    pass\n"
            "else:\n    import app.service\n"
        ),
    ],
)
def test_a_look_alike_type_checking_guard_is_a_runtime_edge(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    files = {**BASE, "src/app/client.py": source}
    contract = rules(type_checking=False)
    result = verdict(release_core, project(tmp_path, files, contract_rules=contract))
    assert rows(result)["FORBID"] == "FAIL", result


@pytest.mark.skipif(os.name != "posix", reason="needs POSIX links")
def test_a_linked_package_directory_gives_unknown(release_core: Path, tmp_path: Path) -> None:
    files = {
        **BASE,
        "src/app/client/__init__.py": "",
        "elsewhere/sub/__init__.py": "import app.service\n",
    }
    files.pop("src/app/client.py")
    root = tmp_path / "repo"
    root.mkdir()
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    (root / "src/app/client/sub").symlink_to("../../../elsewhere/sub")
    result = verdict(release_core, project(root, {}))
    assert set(rows(result).values()) == {"UNKNOWN"}, result
    assert "linked_source" in json.dumps(result["frame"]), result


def test_a_component_outside_the_namespace_gives_no_pass(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, BASE)
    # A node outside the scan roots: its directory lies outside the namespace of the scan.
    (root / "zzz" / "other").mkdir(parents=True)
    (root / "zzz" / "other" / ".archkeel.json").write_text(json.dumps(node("outside")))
    commit_tree(root)
    result = verdict(release_core, root)
    # Per rule: the four rules over components hold; the rule over written effects does not.
    held = {rule for rule, status in rows(result).items() if status == "UNKNOWN"}
    assert held == {*PYTHON_DEFAULTS, "ASSIGN", "CYCLES", "EXTERNAL", "FORBID"}, rows(result)
    assert "lies outside the scan roots" in json.dumps(result["frame"]["explained"]), result


def test_a_stub_beside_its_source_passes(release_core: Path, tmp_path: Path) -> None:
    files = {
        "src/app/client/__init__.pyi": "__import__('app.service')\n",
        "src/app/__init__.pyi": "",
    }
    root = project(tmp_path, {**BASE, **files})
    assert (root / "src/app/client/__init__.py").is_file()  # the source beside the stub
    result = verdict(release_core, root)
    assert set(rows(result).values()) == {"PASS"}, result


def test_a_poetry_caret_requirement_is_read(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, BASE)
    (root / "pyproject.toml").write_text('[tool.poetry.dependencies]\npython = "^3.9"\n')
    subprocess.run(
        ["git", "-C", str(root), "commit", "-qam", "poetry"],
        check=True,
        env={
            **os.environ,
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@t",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@t",
        },
    )
    refused = command(release_core, root, "--text")
    assert refused.returncode == 2 and "3.9" in refused.stdout, refused.stdout
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.11"\n')
    result = verdict(release_core, root)
    assert set(rows(result).values()) == {"PASS"}, result


@pytest.mark.parametrize(
    "source",
    [
        "__import__('app.service')\n",
        "import importlib\nimportlib.import_module('app.service')\n",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    __import__('app.service')\n",
    ],
)
def test_a_literal_call_is_a_runtime_edge_for_a_rule_without_type_checking(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    # AD-472: the guard proof covers import statements only, so a call is never type-only.
    files = {**BASE, "src/app/client.py": source}
    contract = rules(type_checking=False)
    result = verdict(release_core, project(tmp_path, files, contract_rules=contract))
    assert rows(result)["FORBID"] == "FAIL", result
