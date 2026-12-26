# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Python import rules keep their evidence when the scan cannot close a case."""

from __future__ import annotations

import json
import os
from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, command, edit_json, project, rows, rules, verdict


@pytest.mark.parametrize("member", ["version", "entry_points"])
def test_metadata_runtime_read_keeps_its_window(
    release_core: Path, tmp_path: Path, member: str
) -> None:
    source = f"import importlib.metadata as metadata\nmetadata.{member}('x')\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    frame = result["frame"]
    sites = [frame["locations"][e] for gap in frame["collection_gaps"] for e in gap["evidence"]]
    assert any(site["path"] == "src/app/client/__init__.py" and site["line"] == 2 for site in sites)


UNREAD_EXPRESSION = r"(__import__('app.service'), '\N{TANGUT IDEOGRAPH-17000}', int)[2]"
UNREAD_ANNOTATION = "(" * 150 + UNREAD_EXPRESSION + ")" * 150


@pytest.mark.parametrize(
    ("source", "line"),
    [
        (f'\nx: r"{UNREAD_ANNOTATION}"\n', 2),
        ('x: "not valid code ("\n', 1),
        ('def f() -> "a b": ...\n', 1),
        ('x: int | "a b"\n', 1),
        ('ref = "a b"\nx: ref\n', 1),
        ('from typing import ForwardRef\nref = ForwardRef("a b")\n', 2),
        ('from typing import Annotated\nx: Annotated["a b", "free text"]\n', 2),
    ],
)
def test_unread_type_text_holds_the_rules_that_read_it(
    release_core: Path, tmp_path: Path, source: str, line: int
) -> None:
    reverse = {**rules()[0], "id": "REVERSE", "source": "app.service", "target": "app.client"}
    root = project(
        tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[*rules(), reverse]
    )
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.13"\n')
    edit_json(root, "src/app/client/.archkeel.json", lambda node: node.pop("requires"))
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert rows(result)["REVERSE"] == "PASS"
    assert rows(result)["ASSIGN"] == "PASS"
    frame = result["frame"]
    [gap] = frame["collection_gaps"]
    assert gap["kind"] == "source_resolution_gap"
    assert gap["reason"] == "unreadable_source: annotation"
    [site] = [frame["locations"][evidence] for evidence in gap["evidence"]]
    assert (site["path"], site["line"]) == ("src/app/client/__init__.py", line)


@pytest.mark.parametrize(
    "source",
    [
        'registry = {"first name": str}\nx: registry["first name"]\n',
        'from pydantic import constr\nname: constr(pattern="^[a-z]+$")\n',
        'from pydantic import Field\nx: Field(description="Free text (a)")\n',
        'from typing import Annotated\nx: Annotated[int, "free text"]\n',
        'from typing import Literal\nx: Literal["not code"]\n',
    ],
)
def test_annotation_data_does_not_leave_an_import_gap(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=rules()[:1])
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "PASS"
    assert not result["frame"]["collection_gaps"]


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
    assert done.returncode == (3 if entry.endswith(".py") else 2), result
    if entry.endswith(".py"):
        assert result["status"] == "UNKNOWN", result
        assert set(rows(result).values()) == {"UNKNOWN"}, result
        assert "src/app/locked/hidden.py" in json.dumps(result["frame"]["collection_gaps"])
    else:
        # The repository survey refuses a directory that it cannot list, before the collector.
        # AD-735: a refusal has no verdict, so its status is null.
        assert result["status"] is None and result["outcome"] == "command_refused", result
        assert result["refusal"]["kind"] == "collection_refused", result
