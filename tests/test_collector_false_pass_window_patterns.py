# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A new site or changed evidence does not inherit a window pattern (AD-1820)."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from test_cli_typescript_window_patterns import (
    ACCEPTANCE,
    BODY,
    PAGE,
    SOURCE,
    WRITE,
    WRITER,
    browser_project,
    entry,
    scan,
    write_pattern,
)

CHANGES = {
    "new-use": (SOURCE, BODY + "Math.abs(-2);\n"),
    "other-global": (SOURCE, BODY + "Number('1');\n"),
    "duplicate-anchor": (SOURCE, BODY * 2),
    "new-page": ("another.html", '<script src="./outside.js"></script>\n' + PAGE),
    "writer-facts": (WRITER, WRITE.replace("42", "44")),
    "launch-facts": ("app.js", WRITE + BODY),
}


@pytest.mark.parametrize(
    ("change", "expected_accepted", "expected_open"),
    [
        ("new-use", 1, 1),
        ("other-global", 1, 1),
        ("new-page", 0, 1),
        ("writer-facts", 0, 1),
        ("launch-facts", 0, 1),
        ("widened-bound", 0, 1),
        ("duplicate-anchor", 0, 2),
    ],
)
def test_a_pattern_does_not_accept_new_or_changed_facts(
    release_core: Path, tmp_path: Path, change: str, expected_accepted: int, expected_open: int
) -> None:
    root = browser_project(tmp_path)
    pattern = entry(root, scan(release_core, root))
    if change == "widened-bound":
        pattern["bound"]["modules"].append("app.src.a.other_x2e_ts")
    write_pattern(root, pattern)
    if change in CHANGES:
        path, content = CHANGES[change]
        (root / path).write_text(content)
        if path.endswith((".ts", ".js")) and (node := shutil.which("node")):
            subprocess.run([node, "--input-type=module", "-e", content], check=True)

    after = scan(release_core, root)
    assert after["rules"][ACCEPTANCE][1] == "UNKNOWN"
    windows = after["windows"][ACCEPTANCE]
    closed = [window["id"] for window in windows if window.get("approval")]
    assert len(closed) == expected_accepted
    assert len(windows) - len(closed) == expected_open
    assert after["window_patterns"][ACCEPTANCE]["PAGE-GLOBALS"] == {
        "expected": 1,
        "accepted": {"count": expected_accepted, "ids": closed},
    }
    if change in {"writer-facts", "new-page"}:
        assert any("stale" in window["action"] for window in windows)
    if change == "widened-bound":
        assert any("not approved" in window["action"] for window in windows)
