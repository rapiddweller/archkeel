# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript is checked at import level (AD-2260): a global write is no door.

Consumer: `archkeel validate` on a TypeScript project, through the release core. The tests that
pinned the resolution of a write to `window`, `globalThis` or a script global are deleted with
that resolution (rule 11). What stays: the project fixture and the honest project, which gives PASS.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from core_support import run, runtime_status
from corpus_support import commit_tree
from test_collector_false_pass_sources import BASE

from archkeel.cli import core_only

pytestmark = pytest.mark.usefixtures("typescript_compiler")

# A module file: `export {}` makes the file a module, so its top-level names stay local.
MODULE = "export {};\n"


def _project(tmp_path: Path, write: str, use: str, *, host: str = "") -> Path:
    root = tmp_path / "repo"
    files = {**BASE, "src/a/a.ts": use, "src/b/b.ts": write + "\n"}
    if host:
        files["src/a/host.d.ts"] = host
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    commit_tree(root)
    return root


def _verdict(root: Path, binary: Path) -> tuple[int, dict[str, Any]]:
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        return run("validate", "--root", str(root))


def _requires(document: dict[str, Any]) -> str | None:
    frame = document.get("frame", {})
    return runtime_status(frame, "REQUIRES") if "REQUIRES" in frame.get("rules", {}) else None


def test_an_honest_project_gives_pass(tmp_path: Path, release_core: Path) -> None:
    root = _project(tmp_path, MODULE + "export const b = 1;", "export const a = 1;\n")
    code, document = _verdict(root, release_core)
    assert (code, document["status"]) == (0, "PASS"), document
