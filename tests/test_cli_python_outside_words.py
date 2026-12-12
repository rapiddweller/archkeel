# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""Outside extension text is not evidence of a write inside the scan."""

from pathlib import Path

from test_cli_native_python_imports import project, verdict


def test_outside_words_do_not_hide_an_inside_forbidden_import(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/client.py": "import app.service\n",
            "src/app/service.py": "VALUE = 1\n",
            "vendor/patch.c": 'PyImport_ImportModule("app.service");\n',
        },
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["FORBID"][1] == "FAIL"
    assert not any(
        window.get("file") == "vendor/patch.c"
        for windows in frame["windows"].values()
        for window in windows
    )


def test_inside_written_name_setattr_remains_a_window(release_core: Path, tmp_path: Path) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/client.py": "import app.service\nsetattr(app.service, 'VALUE', 2)\n",
            "src/app/service.py": "VALUE = 1\n",
            "vendor/patch.c": 'PyImport_ImportModule("app.service");\n',
        },
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        frame["locations"][evidence]["path"] == "src/app/client/__init__.py"
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        for evidence in window["evidence"]
    )


def test_outside_python_strings_do_not_create_a_window(release_core: Path, tmp_path: Path) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/client.py": "VALUE = 1\n",
            "src/app/service.py": "VALUE = 1\n",
            "outside.py": "import sys\nsys.modules['app.service'].VALUE = 2\n",
        },
    )
    frame = verdict(release_core, root)["frame"]
    # Not claimed: PASS. An outside script that writes `sys.modules[...].VALUE` now holds the rule
    # (UNKNOWN, the safe direction); it still creates no window of its own.
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN"
    assert not any(
        window.get("file") == "outside.py" for w in frame["windows"].values() for window in w
    )


def test_inside_source_rewrite_has_no_window_yet(release_core: Path, tmp_path: Path) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/client.py": "open('src/app/service.py', 'w').write('VALUE = 2\\n')\n",
            "src/app/service.py": "VALUE = 1\n",
        },
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame["windows"]
