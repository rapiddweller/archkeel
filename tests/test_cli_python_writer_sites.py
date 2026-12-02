# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each Python writer has a separate window (AD-2471)."""

import subprocess
import sys
from pathlib import Path

from test_cli_native_python_imports import BASE, project, rows, verdict


def test_two_writes_on_one_line_have_distinct_windows(release_core: Path, tmp_path: Path) -> None:
    source = "from app import service\nservice.VALUE = 2; service.OTHER = 3\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    subprocess.run(
        [sys.executable, "-c", source],
        cwd=root / "src",
        check=True,
    )
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL", result
    windows = [
        window
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
        if "module namespace can change" in window["cause"]
    ]
    assert len(windows) == 2, windows
    assert len({window["id"] for window in windows}) == 2, windows
    locations = result["frame"]["locations"]
    sites = [locations[window["evidence"][0]] for window in windows]
    assert [site["line"] for site in sites] == [2, 2], sites
    assert len({window["evidence"][0] for window in windows}) == 2, windows
