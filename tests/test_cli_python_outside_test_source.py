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
import re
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


def collect_all(text: str, toml: bool) -> str:
    """Add `python_files = *.py` before the first `testpaths` option.

    A testpath tells pytest where to look; only a file that matches `python_files` is collected.
    The default patterns equal the name rule that already applies, so a row that checks the reading
    of the configuration needs a pattern that takes the writer `helper.py`.
    """
    value = '["*.py"]' if toml else "*.py"
    return re.sub(r"(?m)^testpaths =", f"python_files = {value}\ntestpaths =", text, count=1)


def tree(
    root: Path,
    extra: dict[str, Any],
    pyproject: str = "",
    *,
    collected: bool = False,
    roots: str = '["src"]',
) -> Path:
    if collected:
        extra = {
            name: collect_all(text, name.endswith(".toml")) if isinstance(text, str) else text
            for name, text in extra.items()
        }
        pyproject = collect_all(pyproject, toml=True)
    rules: list[dict[str, Any]] = [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}]
    project(root, {**FILES, **extra}, contract_rules=rules, roots=roots)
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
    assert interface(release_core, tree(tmp_path, extra, pyproject, collected=True)) == "PASS"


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
    assert (
        interface(release_core, tree(tmp_path, {**files, **writer}, pyproject, collected=True))
        == "PASS"
    )


@pytest.mark.parametrize("name", sorted(CONFIG_WITHHOLDS))
def test_a_path_that_pytest_does_not_name_stays_product_code(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files, pyproject, writer = CONFIG_WITHHOLDS[name]
    result = interface(
        release_core, tree(tmp_path, {**files, writer: PATCH}, pyproject, collected=True)
    )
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
    assert interface(release_core, tree(tmp_path, extra, pyproject, collected=True)) == "UNKNOWN"


# #2240, the verification of PR 2255: `testpaths = ["src"]` with `roots = ["src/app"]` (a doctest
# setup). `src/shim.py` is outside the root and production imports it. A testpath tells pytest
# where to look; it does not make each file there a test.
DOCTEST = '["src/app"]'
SHIM = "import app.service\n\nsetattr(app.service.Box, 'extra', 1)\n"
IMPORTS_SHIM = "import shim\nfrom app.service import BOX\n\nprint(BOX)\n"


def paths(*entries: str, files: str = "") -> str:
    items = ", ".join(f'"{entry}"' for entry in entries)
    return f"[tool.pytest.ini_options]\ntestpaths = [{items}]\n{files}"


@pytest.mark.parametrize(
    ("extra", "pyproject"),
    [
        ({"src/shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM}, paths("src")),
        ({"src/shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM}, paths("src/")),
        ({"src/shim.py": SHIM}, paths("src")),
        ({"src/shim.py": SHIM}, paths("src/")),
        ({"src/shim.py": SHIM}, paths(".")),
        ({"shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM}, paths(".")),
        ({"src/app/shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM}, paths("src/app")),
        ({"src/app/helper.py": SHIM}, paths("src/app", files='python_files = ["*.py"]\n')),
        (
            {"src/shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM},
            paths("src", files='python_files = ["*.py"]\n'),
        ),
        (
            {"src/shim.py": SHIM, "src/app/client.py": IMPORTS_SHIM},
            paths("src", files='python_files = ["check_*.py"]\n'),
        ),
        ({"src/helper.py": SHIM}, paths("src", files='python_files = ["check_*.py"]\n')),
        ({"src/helper.py": SHIM}, paths("src", files="python_files = []\n")),
    ],
    ids=[
        "src-imported",
        "src-slash-imported",
        "src",
        "src-slash",
        "dot",
        "dot-imported",
        "testpath-equals-root",
        "testpath-equals-root-collected",
        "src-collects-all-imported",
        "src-pattern-imported",
        "src-pattern-other-name",
        "src-no-pattern",
    ],
)
def test_a_testpath_does_not_make_each_file_there_a_test(
    release_core: Path, tmp_path: Path, extra: dict[str, str], pyproject: str
) -> None:
    assert interface(release_core, tree(tmp_path, extra, pyproject, roots=DOCTEST)) == "UNKNOWN"


@pytest.mark.parametrize(
    ("extra", "pyproject"),
    [
        ({"src/conftest.py": SHIM}, paths("src")),
        ({"src/test_shim.py": SHIM}, paths("src")),
        ({"src/tool.py": SHIM}, paths("src", files='python_files = ["*.py"]\n')),
        ({"src/check_tool.py": SHIM}, paths("src", files='python_files = ["check_*.py"]\n')),
    ],
    ids=["conftest", "default-pattern", "all-files", "pattern"],
)
def test_a_collected_file_under_a_testpath_is_test_source(
    release_core: Path, tmp_path: Path, extra: dict[str, str], pyproject: str
) -> None:
    assert interface(release_core, tree(tmp_path, extra, pyproject, roots=DOCTEST)) == "PASS"


# Codex on PR 2255: production runs what a retained outside file imports. A shim that production
# imports can import `conftest.py` or a test helper, and Python then runs the writer.
CHAIN_ROOTS = '["src/app"]'


@pytest.mark.parametrize(
    "extra",
    [
        {"shim.py": "import conftest\n", "conftest.py": SHIM},
        {"shim.py": "import tests.helper\n", "tests/helper.py": SHIM},
        {"shim.py": "import middle\n", "middle.py": "import conftest\n", "conftest.py": SHIM},
        {"shim.py": "from tests import helper\n", "tests/helper.py": SHIM},
    ],
    ids=["conftest", "tests-helper", "two-steps", "from-import"],
)
def test_a_test_source_that_a_retained_outside_file_imports_is_product_code(
    release_core: Path, tmp_path: Path, extra: dict[str, str]
) -> None:
    extra = {**extra, "src/app/client.py": IMPORTS_SHIM}
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "UNKNOWN"


def test_a_shim_that_imports_no_test_source_keeps_the_proof(
    release_core: Path, tmp_path: Path
) -> None:
    extra = {"shim.py": "import os\n", "conftest.py": SHIM, "src/app/client.py": IMPORTS_SHIM}
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "PASS"


# Codex on PR 2255, second round, and the fail-closed rule: an import that the walk cannot resolve
# exactly in a retained outside file reads the test source near it.
PACKAGE = {"shim/conftest.py": SHIM}
RELATIVE = {**PACKAGE, "shim/__init__.py": "from . import conftest\n"}
LITERAL = {
    **PACKAGE,
    "shim/__init__.py": 'import importlib\n\nimportlib.import_module("shim.conftest")\n',
}
DUNDER = {**PACKAGE, "shim/__init__.py": '__import__("shim.conftest")\n'}
UNRESOLVED = {
    "computed-import-module": (
        'import importlib\n\nNAME = "conf" + "test"\nimportlib.import_module("shim." + NAME)\n'
    ),
    "computed-dunder-import": 'NAME = "conf" + "test"\n__import__("shim." + NAME)\n',
    "relative-star": "from .sub import *\n",
    "relative-literal": 'import importlib\n\nimportlib.import_module(".conftest", "shim")\n',
    "spec-from-file": (
        'import importlib.util\n\nimportlib.util.spec_from_file_location("c", "shim/conftest.py")\n'
    ),
    "runpy": 'import runpy\n\nrunpy.run_path("shim/conftest.py")\n',
    "sys-path-insert": 'import sys\n\nsys.path.insert(0, "shim")\n',
    "sys-path-assign": 'import sys\n\nsys.path = ["shim"]\n',
    "sys-path-augment": 'import sys\n\nsys.path += ["shim"]\n',
    "from-sys-path": "from sys import path\n",
}


@pytest.mark.parametrize(
    "extra",
    [
        RELATIVE,
        LITERAL,
        DUNDER,
        {**PACKAGE, "shim/__init__.py": "from .. import conftest\n"},
        {**PACKAGE, "shim/__init__.py": "from shim import conftest\n"},
        {**PACKAGE, "shim/__init__.py": "from shim.conftest import Box\n"},
        {
            "other/conftest.py": SHIM,
            "shim/__init__.py": "from other import conftest\n",
        },
    ],
    ids=[
        "relative-import",
        "literal-import-call",
        "literal-dunder-import",
        "relative-above",
        "absolute-from-import",
        "absolute-from-module",
        "absolute-sibling-package",
    ],
)
def test_the_imports_of_a_retained_outside_package_are_resolved(
    release_core: Path, tmp_path: Path, extra: dict[str, str]
) -> None:
    extra = {**extra, "conftest.py": SHIM, "src/app/client.py": IMPORTS_SHIM}
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "UNKNOWN"


@pytest.mark.parametrize("form", sorted(UNRESOLVED))
def test_an_unresolved_import_reads_the_test_source_near_it(
    release_core: Path, tmp_path: Path, form: str
) -> None:
    extra = {
        **PACKAGE,
        "shim/__init__.py": UNRESOLVED[form],
        "shim/sub.py": "X = 1\n",
        "src/app/client.py": IMPORTS_SHIM,
    }
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "UNKNOWN"


def test_an_unresolved_import_reads_the_test_source_under_the_same_testpath(
    release_core: Path, tmp_path: Path
) -> None:
    extra = {
        "checks/run.py": UNRESOLVED["sys-path-insert"],
        "checks/deep/check_a.py": SHIM,
        "src/app/client.py": IMPORTS_SHIM,
    }
    config = paths("checks", files='python_files = ["check_*.py"]\n')
    assert interface(release_core, tree(tmp_path, extra, config, roots=CHAIN_ROOTS)) == "UNKNOWN"


def test_a_root_script_with_sys_path_reads_the_conftest_beside_it(
    release_core: Path, tmp_path: Path
) -> None:
    extra = {"run.py": UNRESOLVED["sys-path-insert"], "conftest.py": SHIM}
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "UNKNOWN"


@pytest.mark.parametrize(
    "extra",
    [
        {"tools/run.py": UNRESOLVED["sys-path-insert"], "conftest.py": SHIM},
        {"tools/run.py": UNRESOLVED["sys-path-insert"], "tests/helper.py": SHIM},
        {"run.py": UNRESOLVED["sys-path-insert"], "deep/conftest.py": SHIM},
    ],
    ids=["other-directory", "other-tests-directory", "root-script-deep-conftest"],
)
def test_an_unresolved_import_far_from_the_test_source_keeps_the_proof(
    release_core: Path, tmp_path: Path, extra: dict[str, str]
) -> None:
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == "PASS"


@pytest.mark.parametrize(
    ("held", "expected"),
    [("AREAS = {}\n", "PASS"), (SHIM, "UNKNOWN")],
    ids=["no-write", "write-to-a-class-of-the-scan"],
)
def test_a_literal_name_does_not_gap_the_far_test_file_it_reads(
    release_core: Path, tmp_path: Path, held: str, expected: str
) -> None:
    extra = {
        "tools/run.py": 'import sys\n\nsys.path.insert(0, ".")\nfrom areas import AREAS\n',
        "tests/areas.py": held,
        "src/app/client.py": IMPORTS_SHIM,
    }
    assert interface(release_core, tree(tmp_path, extra, roots=CHAIN_ROOTS)) == expected
