# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1969, #1970, AD-1059: the standard library imports by a string or hands out a code object.

Consumer: `archkeel validate`. `app.consumer` may not depend on `app.lib`. Each plant imports
`app.lib` under CPython 3.12 (the test asserts it), so the rule must be UNKNOWN or FAIL, never PASS.
A project function or method with the name of a standard library importer stays PASS.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from core_support import runtime_status
from python_stdlib_importer_plants import CONTROLS, WINDOWS, P
from test_collector_false_pass_python_trojan_attribute import _loads_lib, _root, _verdict

pytestmark = pytest.mark.skipif(shutil.which("python3.12") is None, reason="Python is the oracle")


@pytest.mark.parametrize("name", sorted(P))
def test_a_string_importer_of_the_standard_library_is_never_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root = _root(tmp_path, P[name])
    assert _loads_lib(root), "CPython must import app.lib: the plant is real"
    frame = _verdict(root, release_core, monkeypatch)["frame"]

    assert runtime_status(frame, "NO-LIB") in {"FAIL", "UNKNOWN"}, frame


@pytest.mark.parametrize("name", sorted(CONTROLS))
def test_project_objects_and_unrelated_names_stay_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root = _root(tmp_path, CONTROLS[name])
    assert not _loads_lib(root), "CPython must leave app.lib unloaded: the control is clean"
    frame = _verdict(root, release_core, monkeypatch)["frame"]

    assert frame["rules"]["NO-LIB"][1] == "PASS", frame


@pytest.mark.parametrize("name", sorted(WINDOWS))
def test_a_standard_library_importer_without_a_module_argument_keeps_its_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    root = _root(tmp_path, WINDOWS[name])
    assert not _loads_lib(root)
    frame = _verdict(root, release_core, monkeypatch)["frame"]
    assert runtime_status(frame, "NO-LIB") == "FAIL", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert any(
        gap["reason"].startswith("dynamic_import:") and gap["evidence"]
        for gap in frame["collection_gaps"]
    )
