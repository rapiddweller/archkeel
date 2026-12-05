# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Validate a small TypeScript repository with the release core."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from core_support import run
from corpus_support import commit_tree
from test_collector_false_pass_sources import BASE

from archkeel.cli import core_only


def _validate(
    tmp_path: Path,
    release_core: Path,
    extra: dict[str, str],
    *,
    caller: str = "src/a/a.ts",
    expected_exit: int | None = None,
) -> dict[str, Any]:
    root = tmp_path / "repo"
    files = {
        **BASE,
        caller: "window.open();\n",
        "src/b/b.ts": "export function hidden() {}\n",
        **extra,
    }
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    commit_tree(root)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        code, result = run("validate", "--root", str(root))
        if expected_exit is not None:
            assert code == expected_exit
        return result
