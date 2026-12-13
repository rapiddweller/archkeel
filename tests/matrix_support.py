# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The fixture matrix: the runs of `fixtures/matrix.json` for the tests that walk it."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
MATRIX = ROOT / "fixtures" / "matrix.json"


def load_runs(matrix: Path = MATRIX) -> list[dict[str, Any]]:
    """The runs of the matrix in table order, each with the key of its fixture."""
    table = json.loads(matrix.read_text())["fixtures"]
    return [
        {**run, "fixture": name, "language": entry["language"]}
        for name, entry in sorted(table.items())
        for run in entry["runs"]
    ]


def showcase_runs(matrix: Path = MATRIX) -> list[dict[str, Any]]:
    """The runs of the table; a run with `"showcase": false` is a test fixture only."""
    return [run for run in load_runs(matrix) if run.get("showcase", True)]
