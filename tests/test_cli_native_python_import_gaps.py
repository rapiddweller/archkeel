# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Python import rules keep their evidence when the scan cannot close a case."""

from __future__ import annotations

import json
import os
from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, RULE, command, project, rows, verdict


@pytest.mark.parametrize("member", ["version", "entry_points"])
def test_metadata_runtime_read_keeps_its_window(
    release_core: Path, tmp_path: Path, member: str
) -> None:
    source = f"import importlib.metadata as metadata\nmetadata.{member}('x')\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    frame = result["frame"]
    sites = [frame["locations"][e] for gap in frame["collection_gaps"] for e in gap["evidence"]]
    assert any(site["path"] == "src/app/client.py" and site["line"] == 2 for site in sites)


@pytest.mark.parametrize("kind", ["class", "function", "alias"])
def test_reserved_type_parameter_leaves_a_named_gap(
    release_core: Path, tmp_path: Path, kind: str
) -> None:
    fixture = Path(__file__).resolve().parents[1] / "native/python/tests/fixtures"
    source = (fixture / f"reserved-{kind}.txt").read_text()
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.12"\n')
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert "src/app/client.py:2" in json.dumps(result)


@pytest.mark.parametrize(
    ("source", "expected", "why"),
    [
        # AD-564: each gap states its effect, and the row names what the rule reads of it. An
        # import of a project module that the scan does not find can load unseen code.
        (
            "import app.missing\n",
            "UNKNOWN",
            "1 gap leaves unknown what the rule reads: the code of every module",
        ),
        (
            "def load(name):\n    return __import__(name)\n",
            "PASS",
            "",
        ),
        ("import os\n", "PASS", ""),
    ],
)
def test_requires_with_a_coverage_gap_has_a_rule_row(
    release_core: Path, tmp_path: Path, source: str, expected: str, why: str
) -> None:
    contract = [{**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=contract)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    if expected == "UNKNOWN":
        assert why in result["frame"]["explained"]["REQUIRES"]
        assert result["exit_code"] == 2
    elif result["frame"]["windows"]["WINDOWS-ACCEPTED"]:
        assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
        assert result["frame"]["rule_windows"]["REQUIRES"]["count"] == 1
        assert result["exit_code"] == 2
    else:
        assert result["exit_code"] == 0


GAPS = {
    "dynamic_import": {"src/app/client.py": "import importlib\nimportlib.import_module(name)\n"},
    "dynamic_import ": {"src/app/client.py": "__import__('app.' + name)\n"},
    "dynamic_import  ": {"src/app/client.py": "exec('import app.service')\n"},
    "import_system_change": {"src/app/client.py": "import sys\nsys.path.insert(0, 'x')\n"},
    "project_module_not_found": {
        "src/app/client.py": "import app.space\n",
        "src/app/space/inner.py": "",
    },
    "star_import": {"src/app/client.py": "from app import *\n"},
    "reexport_ambiguity": {
        "src/app/__init__.py": "service = 1\n",
        "src/app/client.py": "from app import service\n",
    },
    "relative_import_beyond_top": {"src/app/client.py": "from ... import other\n"},
    "exception_gap": {"src/app/client.py": "def broken(:\n"},
    "exception_gap ": {"src/app/client.py": b"x = '\xff'\n"},
    "stub_or_compiled_module": {"src/app/extra.pyi": "x: int\n"},
    "dynamic_import#submodule": {
        "src/app/client.py": "import importlib.util\nimportlib.import_module('app.service')\n"
    },
    "dynamic_import#from": {
        "src/app/client.py": "from importlib import import_module\nimport_module('app.service')\n"
    },
    "dynamic_import#computed": {
        "src/app/client.py": "import importlib\nimportlib.import_module('app.' + name)\n"
    },
    "stub_or_compiled_module ": {"src/app/fast.cpython-311-darwin.so": "\0"},
    "duplicate_module": {"lib/app/service.py": "VALUE = 2\n"},
    "duplicate_module#package": {"lib/app/service/__init__.py": "VALUE = 2\n"},
    "module_outside_layout": {"src/app/inner/app/deep.py": ""},
    # Review controls: preserve each window unless a fixed load is proven.
    "dynamic_import#alias": {
        "src/app/client.py": "from importlib import import_module as load\nload('app.service')\n"
    },
    "dynamic_import#value": {
        "src/app/client.py": (
            "import importlib\nload = importlib.import_module\nload('app.service')\n"
        )
    },
    "dynamic_import#getattr": {
        "src/app/client.py": "import importlib\ngetattr(importlib, 'import_' + 'module')('x')\n"
    },
    "dynamic_import#builtins": {"src/app/client.py": "import builtins\nbuiltins.exec('x')\n"},
    "dynamic_import#runner": {"src/app/client.py": "run = exec\nrun('import app.service')\n"},
    "dynamic_import#dunder": {"src/app/client.py": "f = __import__\nf('app.service')\n"},
    "dynamic_import#pickle": {"src/app/client.py": "import pickle\npickle.loads(data)\n"},
    "dynamic_import#patch": {
        "src/app/client.py": "from unittest import mock\nmock.patch('app.service.VALUE')\n"
    },
    "dynamic_import#compile": {"src/app/client.py": "compile(text, 'f', 'exec')\n"},
    "dynamic_import#setattr": {"src/app/client.py": "import sys\nsetattr(sys, 'path', [])\n"},
    "import_system_change#alias": {"src/app/client.py": "import sys as s\ns.path.insert(0, 'x')\n"},
    "import_system_change#from": {
        "src/app/client.py": "from sys import path\npath.insert(0, 'x')\n"
    },
    "import_system_change#sort": {"src/app/client.py": "import sys\nsys.path.sort()\n"},
    "import_system_change#loop": {
        "src/app/client.py": "import sys\nfor sys.path in [['x']]:\n    pass\n"
    },
    "exception_gap#encoding": {"src/app/client.py": "# coding: utf-7\nimport os\n"},
    "project_module_not_found#from": {
        "src/app/client.py": "from app import space\n",
        "src/app/space/inner.py": "",
    },
    "project_module_not_found#relative": {
        "src/app/client.py": "from . import space\n",
        "src/app/space/inner.py": "",
    },
    "stub_or_compiled_module#pyw": {"src/app/window.pyw": "import app.service\n"},
}


# AD-564: these kinds state an effect on the code. It leaves the files and their names known, so
# the rule on the files has its verdict. A missing input can still hold a rule on imports.
STATED = (
    "dynamic_import",
    "import_system_change",
    "star_import",
    "reexport_ambiguity",
    "project_module_not_found",
    "relative_import_beyond_top",
)


@pytest.mark.parametrize("gap", sorted(GAPS))
def test_each_named_gap_keeps_its_evidence(release_core: Path, tmp_path: Path, gap: str) -> None:
    roots = '["src", "lib"]' if gap.startswith("duplicate_module") else '["src"]'
    if gap.startswith("module_outside_layout"):
        roots = '["src/app/inner"]'
    result = verdict(release_core, project(tmp_path, {**BASE, **GAPS[gap]}, roots=roots))
    kind = gap.split("#")[0].strip()
    files = "PASS" if kind in STATED else "UNKNOWN"
    runtime = kind in {"dynamic_import", "import_system_change"}
    fixed = {
        "dynamic_import#from": "FAIL",
        "dynamic_import#alias": "FAIL",
    }.get(gap, files)
    doors = "PASS" if runtime else "UNKNOWN"
    expected = {
        "FORBID": "FAIL" if fixed == "FAIL" else doors,
        "ASSIGN": files,
        "CYCLES": doors,
        "EXTERNAL": doors,
        "FIXED-RUNTIME-LOAD": fixed,
        "WINDOWS-ACCEPTED": "UNKNOWN" if runtime else files,
    }
    assert rows(result) == expected, result
    expected_exit = ("FAIL", 1) if fixed == "FAIL" else ("UNKNOWN", 2)
    assert (result["status"], result["exit_code"]) == expected_exit
    assert kind in json.dumps(result["frame"]), result


@pytest.mark.skipif(
    os.name != "posix" or os.geteuid() == 0, reason="needs an unprivileged POSIX user"
)
@pytest.mark.parametrize("entry", ["src/app/locked", "src/app/locked/hidden.py"])
def test_an_unreadable_entry_gives_no_pass(release_core: Path, tmp_path: Path, entry: str) -> None:
    files = {**BASE, "src/app/locked/hidden.py": "import app.service\n"}
    root = project(tmp_path, files)
    (root / entry).chmod(0)
    try:
        done = command(release_core, root, "--json")
    finally:
        (root / entry).chmod(0o755)
    result = json.loads(done.stdout)
    assert done.returncode == 2 and result["status"] == "UNKNOWN", result
    if entry.endswith(".py"):
        assert set(rows(result).values()) == {"UNKNOWN"}, result
        assert "src/app/locked/hidden.py" in json.dumps(result["frame"]["collection_gaps"])
    else:
        # The repository survey refuses a directory that it cannot list, before the collector.
        assert result["refusal"]["kind"] == "collection_refused", result
