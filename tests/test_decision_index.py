# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The generated index preserves the status that each decision declares."""

import subprocess
import sys
from pathlib import Path


def test_decision_index_marks_superseded_records() -> None:
    root = Path(__file__).resolve().parents[1]
    output = subprocess.check_output(
        [sys.executable, str(root / "tools" / "decision_index.py")], text=True
    )
    for file, status in (
        ("ad-1860-a-window-with-no-rule-effect-needs-no-approval.md", "superseded"),
        ("ad-991-final-5-0-requires-the-complete-system-frame.md", "superseded in part"),
        (
            "ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md",
            "superseded",
        ),
        ("ad-2030-local-build-tools-check-worker-tree-identity.md", ""),
        ("ad-654-a-proven-lazy-table-key-is-a-re-export-of-its-target.md", "superseded in part"),
        ("ad-944-gap-growth-approvals-count-occurrences.md", "superseded"),
        (
            "ad-1061-the-self-check-is-compared-with-its-base-commit-beside-the-pins.md",
            "superseded",
        ),
    ):
        assert f"]({file}) | {status} |" in output
