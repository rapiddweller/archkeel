# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4522: an open Python call holds the rule on the module that it can reach."""

from __future__ import annotations

import os
import shutil
from pathlib import Path

import pytest
from test_cli_native_python_imports import BASE, project, rows, verdict

SERVICE = "class Service:\n    def save(self): pass\n    def load(self): pass\n"
LINKED = {
    **BASE,
    "src/app/service.py": SERVICE,
    "src/app/facade.py": "from app.service import Service\nREPO = Service()\n",
    "src/app/client.py": "from app.facade import REPO\nREPO.save()\n",
}
OUTSIDE = {**LINKED, "src/app/client.py": "import json\njson.load(json)\n"}


def _forbid(core: Path, root: Path) -> tuple[str, str]:
    """The verdict and its text."""
    result = verdict(core, root)
    return rows(result)["FORBID"], str(result["frame"]["explained"].get("FORBID", ""))


@pytest.mark.parametrize(
    ("source", "line"),
    [
        ("repo.save()\n", 1),
        ("class Client:\n    repo.save()\n", 2),
        ("def run(repo):\n    def nested():\n        repo.save()()\n", 3),
    ],
)
def test_a_call_without_a_target_holds_each_module_with_its_name(
    release_core: Path, tmp_path: Path, source: str, line: int
) -> None:
    status, why = _forbid(release_core, project(tmp_path, {**LINKED, "src/app/client.py": source}))
    assert status == "UNKNOWN"
    assert (
        f"src/app/client/__init__.py:{line}: written call save can reach app.service "
        "without a written import ("
    ) in why


def test_a_linked_call_through_a_facade_holds_the_rule(release_core: Path, tmp_path: Path) -> None:
    status, why = _forbid(release_core, project(tmp_path, LINKED))
    assert status == "UNKNOWN"
    assert (
        "src/app/client/__init__.py:2: written call save can reach app.service "
        "without a written import ("
    ) in why


def test_a_call_outside_the_project_does_not_hold_a_namesake(
    release_core: Path, tmp_path: Path
) -> None:
    assert _forbid(release_core, project(tmp_path, OUTSIDE))[0] == "PASS"


@pytest.mark.skipif(os.name == "nt", reason="the replaced helper is a POSIX script")
@pytest.mark.parametrize(
    ("helper", "cause"),
    [
        (None, "the packaged Pyrefly 1.5.3 executable is missing"),
        ("exit 42", "Pyrefly stopped"),
        ("exit 0", "No such file"),
        (': > "$8"', "the SCIP index has no producer metadata"),
    ],
)
def test_a_failed_helper_keeps_the_calls_open(
    release_core: Path, tmp_path: Path, helper: str | None, cause: str
) -> None:
    core = tmp_path / "bin" / release_core.name
    core.parent.mkdir()
    shutil.copy2(release_core, core)
    if helper:
        script = core.with_name("pyrefly")
        script.write_text(f"#!/bin/sh\n{helper}\n")
        script.chmod(0o755)
    root = project(tmp_path / "project", OUTSIDE)
    status, why = _forbid(core, root)
    assert status == "UNKNOWN"
    assert "written call load can reach app.service" in why
    assert cause in str(verdict(core, root)["frame"])


def test_a_class_called_through_an_attribute_keeps_its_import_finding(
    release_core: Path, tmp_path: Path
) -> None:
    client = (
        "from app.service import Service\n"
        "class Client:\n    kind = Service\n    def make(self): return self.kind()\n"
    )
    files = {**LINKED, "src/app/client.py": client}
    assert _forbid(release_core, project(tmp_path, files))[0] == "FAIL"


RUNNER = {**BASE, "src/app/service.py": "def run(command): pass\n"}
WINDOWS = "def stop():\n    if sys.platform == 'win32': subprocess.run([])\n"


@pytest.mark.parametrize(
    ("head", "body", "expected"),
    [
        ("import subprocess", WINDOWS, "PASS"),
        ("import subprocess\nsubprocess = other", WINDOWS, "UNKNOWN"),
        (
            "try: import subprocess\nexcept ImportError: subprocess = None",
            WINDOWS,
            "UNKNOWN",
        ),
        ("import subprocess", WINDOWS.replace("stop()", "stop(subprocess)"), "UNKNOWN"),
        ("from app import service as subprocess", WINDOWS, "FAIL"),
    ],
)
def test_a_call_in_a_skipped_branch_takes_the_name_of_its_import(
    release_core: Path, tmp_path: Path, head: str, body: str, expected: str
) -> None:
    """Pyrefly gives no target in a branch of another platform."""
    source = f"import sys\n{head}\n{body}"
    root = project(tmp_path, {**RUNNER, "src/app/client.py": source})
    assert _forbid(release_core, root)[0] == expected


@pytest.mark.parametrize(
    ("call", "expected"),
    [
        ("p.current.join()", "UNKNOWN"),
        ("p.join()", "PASS"),
        ("os.path.join('a')", "PASS"),
        ("(lambda p: p.join())(1)", "UNKNOWN"),
    ],
)
def test_an_import_names_only_the_item_of_its_module(
    release_core: Path, tmp_path: Path, call: str, expected: str
) -> None:
    """The import of `plugin` does not name the class of `plugin.current`."""
    service = "class Service:\n    def join(self): pass\n"
    client = f"import os\nimport plugin as p\n\n\ndef run():\n    return {call}\n"
    files = {**BASE, "src/app/service.py": service, "src/app/client.py": client}
    status, why = _forbid(release_core, project(tmp_path, files))
    assert status == expected, why
    assert ("client/__init__.py:6: written call join" in why) == (expected == "UNKNOWN")


@pytest.mark.parametrize(
    ("service", "expected"),
    [
        ("class Service:\n    def save(self): pass\n", "UNKNOWN"),
        ("class Service:\n    @final\n    def save(self): pass\n", "UNKNOWN"),
        ("class Service:\n    @other\n    def save(self): pass\n", "UNKNOWN"),
        ("class Service:\n    if x:\n        def save(self): pass\n", "UNKNOWN"),
        ("@other\ndef save(): pass\n", "UNKNOWN"),
        ("@overload\ndef save(): ...\ndef save(): pass\n", "UNKNOWN"),
        ("def make():\n    class Local:\n        def save(self): pass\n", "UNKNOWN"),
        # No call of `save` can reach these.
        ("def make():\n    def save(): pass\n", "PASS"),
        ("class Service:\n    @property\n    def save(self): return 1\n", "PASS"),
        ("class Service:\n    def load(self): pass\n", "PASS"),
        ("save = 1\n", "PASS"),
    ],
)
def test_an_open_call_can_reach_each_written_function(
    release_core: Path, tmp_path: Path, service: str, expected: str
) -> None:
    client = "def run(repo):\n    repo.save()\n"
    files = {**BASE, "src/app/service.py": service, "src/app/client.py": client}
    assert _forbid(release_core, project(tmp_path, files))[0] == expected
