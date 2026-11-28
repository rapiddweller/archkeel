# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2240: a test source outside the scan roots does not switch off a product proof.

`BOX = Box()` is an instance of a class with no base: the name is no module, so `print(BOX)` hands
no module on. A write to the class by code that can run in the product withholds that proof. A
write by test source (a `conftest.py`, a file under `testpaths`, a file under `tests/`) is no
product runtime.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, RULE, project, verdict

PATCH = "import app.service\n\nsetattr(app.service.Box, 'extra', 1)\n"
FILES = {
    **BASE,
    "src/app/client.py": "from app.service import BOX\n\nprint(BOX)\n",
    "src/app/service.py": "class Box:\n    pass\n\n\nBOX = Box()\n",
}


def tree(root: Path, extra: dict[str, Any], pyproject: str = "") -> Path:
    rules: list[dict[str, Any]] = [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}]
    project(root, {**FILES, **extra}, contract_rules=rules)
    pyproject_path = root / "pyproject.toml"
    pyproject_path.write_text(pyproject_path.read_text() + pyproject)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    for component in contract["components"]:
        if component["label"] == "service":
            component["public"] = ["app.service:BOX", "app.service:Box"]
    path.write_text(json.dumps(contract))
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    for step in (["add", "-A"], [*who, "commit", "-qm", "public"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    return root


def interface(binary: Path, root: Path) -> str:
    return verdict(binary, root)["frame"]["rules"]["INTERFACE"][1]


TESTPATHS = '[tool.pytest.ini_options]\ntestpaths = ["checks"]\n'


def test_without_a_writer_the_instance_is_proven(release_core: Path, tmp_path: Path) -> None:
    assert interface(release_core, tree(tmp_path, {})) == "PASS"


@pytest.mark.parametrize(
    ("extra", "pyproject"),
    [
        ({"conftest.py": PATCH}, ""),
        ({"deep/dir/conftest.py": PATCH}, ""),
        ({"checks/helper.py": PATCH}, TESTPATHS),
        ({"tests/helper.py": PATCH}, ""),
    ],
    ids=["conftest", "nested-conftest", "testpaths", "tests-dir"],
)
def test_a_test_source_writer_keeps_the_proof(
    release_core: Path, tmp_path: Path, extra: dict[str, str], pyproject: str
) -> None:
    assert interface(release_core, tree(tmp_path, extra, pyproject)) == "PASS"


TOML_SCRIPTS = '[tool.pytest.ini_options]\ntestpaths = ["scripts"]\n'
# Each row: the files of the repository, the pyproject text and the writer. pytest reads the
# configuration, so the writer is test source only where pytest would collect it.
CONFIG_KEEPS = {
    "dot-pytest-ini-first": ({".pytest.ini": "[pytest]\ntestpaths = checks\n"}, TOML_SCRIPTS),
    "header-comment": ({"pytest.ini": "[pytest] # note\ntestpaths = checks\n"}, ""),
    "comment-on-other-header": (
        {"pytest.ini": "[other] ; c\nx = 1\n[pytest]\ntestpaths = checks\n"},
        "",
    ),
    "quoted-with-space": ({"pytest.ini": "[pytest]\ntestpaths = 'checks data'\n"}, ""),
    "escaped-space": ({"pytest.ini": "[pytest]\ntestpaths = checks\\ data\n"}, ""),
    "continuation-list": ({"pytest.ini": "[pytest]\ntestpaths =\n    docs\n    checks\n"}, ""),
    "no-break-space-path": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\u00a0data\n"},
        "",
    ),
    "pytest-toml": ({"pytest.toml": '[pytest]\ntestpaths = ["checks"]\n'}, ""),
    "dot-pytest-toml-first": (
        {
            ".pytest.toml": '[pytest]\ntestpaths = ["checks"]\n',
            "pytest.ini": "[pytest]\ntestpaths = scripts\n",
        },
        TOML_SCRIPTS,
    ),
    "native-pyproject-table": ({}, '[tool.pytest]\ntestpaths = ["checks"]\n'),
    "legacy-string": ({}, '[tool.pytest.ini_options]\ntestpaths = "checks"\n'),
    "tox-ini": ({"tox.ini": "[pytest]\ntestpaths = checks\n"}, ""),
    "setup-cfg": ({"setup.cfg": "[tool:pytest]\ntestpaths = checks\n"}, ""),
}
CONFIG_WITHHOLDS = {
    "dot-pytest-ini-first": (
        {".pytest.ini": "[pytest]\ntestpaths = checks\n"},
        TOML_SCRIPTS,
        "scripts/patch.py",
    ),
    "header-comment": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\n[product] # settings\ntestpaths = scripts\n"},
        "",
        "scripts/patch.py",
    ),
    "escaped-space-is-one-path": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\\ data\n"},
        "",
        "data/patch.py",
    ),
    "toml-escaped-space": (
        {},
        '[tool.pytest.ini_options]\ntestpaths = "checks\\\\ data"\n',
        "data/patch.py",
    ),
    "other-option-continuation": (
        {"pytest.ini": "[pytest]\nmarkers =\n    testpaths: scripts\n"},
        "",
        "scripts/patch.py",
    ),
    "continuation-after-header": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\n[product]\n    scripts\n"},
        "",
        "scripts/patch.py",
    ),
    "no-break-space-is-no-separator": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\u00a0scripts\n"},
        "",
        "scripts/patch.py",
    ),
    "pytest-toml-before-ini": (
        {
            "pytest.toml": '[pytest]\ntestpaths = ["checks"]\n',
            "pytest.ini": "[pytest]\ntestpaths = scripts\n",
        },
        "",
        "scripts/patch.py",
    ),
    "dot-pytest-toml-before-ini": (
        {
            ".pytest.toml": '[pytest]\ntestpaths = ["checks"]\n',
            "pytest.ini": "[pytest]\ntestpaths = scripts\n",
        },
        "",
        "scripts/patch.py",
    ),
    "empty-pytest-toml-wins": (
        {"pytest.toml": "", "pytest.ini": "[pytest]\ntestpaths = checks\n"},
        "",
        "checks/helper.py",
    ),
    "option-before-header": (
        {"pytest.ini": "oops = 1\n[pytest]\ntestpaths = scripts\n"},
        "",
        "scripts/patch.py",
    ),
    "native-string-is-refused": (
        {"pytest.toml": '[pytest]\ntestpaths = "scripts"\n'},
        "",
        "scripts/patch.py",
    ),
    "native-pyproject-string-is-refused": (
        {},
        '[tool.pytest]\ntestpaths = "scripts"\n',
        "scripts/patch.py",
    ),
    "native-and-legacy-tables": (
        {},
        '[tool.pytest]\ntestpaths = ["checks"]\n'
        '[tool.pytest.ini_options]\ntestpaths = ["scripts"]\n',
        "scripts/patch.py",
    ),
    "undecodable-pytest-ini-stops": (
        {"pytest.ini": b"[pytest]\ntestpaths = checks\xff\n"},
        TOML_SCRIPTS,
        "scripts/patch.py",
    ),
    "undecodable-tox-ini-stops": (
        {
            "tox.ini": b"[pytest]\ntestpaths = checks\xff\n",
            "setup.cfg": "[tool:pytest]\ntestpaths = scripts\n",
        },
        "",
        "scripts/patch.py",
    ),
    "unclosed-quote": (
        {"pytest.ini": "[pytest]\ntestpaths = 'checks\n"},
        "",
        "checks/helper.py",
    ),
    "duplicate-key": (
        {"pytest.ini": "[pytest]\ntestpaths = checks\ntestpaths = checks\n"},
        "",
        "checks/helper.py",
    ),
    "pytest-ini-without-testpaths-wins": (
        {"pytest.ini": "[pytest]\naddopts = -q\n"},
        TESTPATHS,
        "checks/helper.py",
    ),
    "tox-ini-loses-to-pyproject-table": (
        {"tox.ini": "[pytest]\ntestpaths = checks\n"},
        '[tool.pytest.ini_options]\naddopts = "-q"\n',
        "checks/helper.py",
    ),
}


@pytest.mark.parametrize("name", sorted(CONFIG_KEEPS))
def test_the_configuration_is_read_as_pytest_reads_it(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files, pyproject = CONFIG_KEEPS[name]
    spaced = "checks data" if "space" in name else "checks"
    spaced = "checks\u00a0data" if name == "no-break-space-path" else spaced
    writer = {f"{spaced}/helper.py": PATCH}
    assert interface(release_core, tree(tmp_path, {**files, **writer}, pyproject)) == "PASS"


@pytest.mark.parametrize("name", sorted(CONFIG_WITHHOLDS))
def test_a_path_that_pytest_does_not_name_stays_product_code(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files, pyproject, writer = CONFIG_WITHHOLDS[name]
    result = interface(release_core, tree(tmp_path, {**files, writer: PATCH}, pyproject))
    assert result == "UNKNOWN"


@pytest.mark.parametrize(
    ("extra", "pyproject"),
    [
        ({"scripts/patch.py": PATCH}, ""),
        ({"checks/helper.py": PATCH}, ""),
        ({"checks/helper.py": PATCH}, '[tool.pytest.ini_options]\ntestpaths = ["other"]\n'),
        ({"checks/helper.py": PATCH}, '[tool.pytest.ini_options]\ntestpaths = ["ch*"]\n'),
        ({"checks/helper.py": PATCH}, '[tool.pytest.ini_options]\ntestpaths = ["../checks"]\n'),
        ({"checksum/helper.py": PATCH}, TESTPATHS),
        (
            {
                "src/app/conftest.py": PATCH,
                "src/app/client.py": (
                    "import app.conftest\nfrom app.service import BOX\n\nprint(BOX)\n"
                ),
            },
            "",
        ),
    ],
    ids=[
        "script",
        "no-testpaths",
        "other-testpaths",
        "glob-testpath",
        "parent-testpath",
        "prefix-of-testpath",
        "product-conftest",
    ],
)
def test_a_product_writer_still_withholds_the_proof(
    release_core: Path, tmp_path: Path, extra: dict[str, str], pyproject: str
) -> None:
    assert interface(release_core, tree(tmp_path, extra, pyproject)) == "UNKNOWN"
