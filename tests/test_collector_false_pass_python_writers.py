# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1522 and AD-2210: a writer outside the scan roots leaves a runtime window.

Consumer: `archkeel validate`. `app.consumer` imports `f` from the public package `app.lib`, which
re-exports `app.lib.pub.f`. Code of the repository outside `src` replaces `app.lib.f` with the
private `app.lib._priv.secret`. The written entry passes, and the window records the runtime
uncertainty. A test file is under the stated premise of the run.
"""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from core_support import run
from python_interface_plants import Plant, build

from archkeel.cli import core_only

PREMISE = (
    "Code outside the scan roots, including test code, hands in no module object of the scan and"
    " writes no binding of a module or class of the scan."
    " A namespace package receives no portion from outside the configured import roots."
    " No code outside the scan roots rewrites a scanned source file."
    " Written annotations are type contracts. Scanned code does not modify standard library"
    " or third-party library objects at runtime."
)
LIBRARY = {
    "src/app/lib/__init__.py": "from app.lib.pub import f\n",
    "src/app/lib/pub.py": "def f(): return 'public'\n",
    "src/app/lib/_priv.py": "def secret(): return 'private'\n",
}
WRITER = (
    "from app.lib._priv import secret\nimport app.lib\napp.lib.f = secret\nimport app.consumer\n"
    "assert app.consumer.f() == 'private'\n"
)
# A C extension that replaces the binding when Python imports it (`PyInit_native_patch`).
NATIVE = (
    "#include <Python.h>\n"
    "static struct PyModuleDef module = {PyModuleDef_HEAD_INIT, "
    '"native_patch", NULL, -1, NULL};\n'
    "PyMODINIT_FUNC PyInit_native_patch(void) {\n"
    '    PyObject *lib = PyImport_ImportModule("app.lib");\n'
    '    PyObject *priv = PyImport_ImportModule("app.lib._priv");\n'
    "    if (!lib || !priv) return NULL;\n"
    '    PyObject *secret = PyObject_GetAttrString(priv, "secret");\n'
    '    if (!secret || PyObject_SetAttrString(lib, "f", secret) < 0) return NULL;\n'
    "    Py_DECREF(secret); Py_DECREF(priv); Py_DECREF(lib);\n"
    "    return PyModule_Create(&module);\n}\n"
)


def _validate(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, consumer: str, files: dict
) -> dict:
    root = tmp_path / "repo"
    root.mkdir()
    build(root, Plant("writer", consumer, ("app.lib:f",), {**LIBRARY, **files}))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    return run("validate", "--root", str(root))[1]


@pytest.mark.skipif(shutil.which("python3.12") is None, reason="Python is the oracle")
def test_an_outside_python_writer_keeps_a_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    result = _validate(
        tmp_path, release_core, monkeypatch, "from app.lib import f\n", {"outside.py": WRITER}
    )
    truth = subprocess.run(
        [
            "python3.12",
            "-I",
            "-c",
            "import sys; sys.path[:0] = ['src']; import runpy; runpy.run_path('outside.py')",
        ],
        cwd=tmp_path / "repo",
        capture_output=True,
        text=True,
    )
    assert truth.returncode == 0, truth.stderr

    frame = result["frame"]
    # AD-1118: the script names modules of the scan, so their symbol records are withheld and the
    # rule that reads them is UNKNOWN (the evidence is missing, never a PASS). A write is a window.
    assert any(
        gap["reason"].startswith("outside_file_withholds_symbols: outside.py")
        for gap in frame["collection_gaps"]
    ), frame["collection_gaps"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert any(window["file"] == "outside.py" for window in frame["windows"]["WINDOWS-ACCEPTED"])
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_a_native_writer_outside_the_scan_is_the_stated_premise(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    consumer = "import native_patch\nfrom app.lib import f\n"
    result = _validate(
        tmp_path, release_core, monkeypatch, consumer, {"vendor/native_patch.c": NATIVE}
    )

    frame = result["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame
    assert frame["premise"] == PREMISE


def test_a_test_file_writer_is_the_stated_premise(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    result = _validate(
        tmp_path,
        release_core,
        monkeypatch,
        "from app.lib import f\n",
        {"tests/test_patch.py": WRITER},
    )

    assert result["frame"]["rules"]["BOUNDARY"][1] == "PASS", result["frame"]
    assert result["frame"]["premise"] == PREMISE
