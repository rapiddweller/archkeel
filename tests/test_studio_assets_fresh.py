# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A changed schema or generator makes the Studio assets stale: no build keeps old code."""

import os
import time
from pathlib import Path

import pytest

from tools import studio_ui


def _tree(root: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    studio, assets = root / "studio", root / "assets"
    monkeypatch.setattr(studio_ui, "ROOT", root)
    monkeypatch.setattr(studio_ui, "STUDIO", studio)
    monkeypatch.setattr(studio_ui, "ASSETS", assets)
    for path in (
        *studio_ui.generator_inputs(),
        studio / "tsconfig.json",
        studio / "package-lock.json",
        root / "tools/browser-runtime/package-lock.json",
        studio / "src/app.ts",
    ):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("x", encoding="utf-8")
    outputs = [
        assets / "explorer-app.js",
        assets / "explorer-app.css",
        assets / "explorer-react-flow-licenses.txt",
        assets / "app.js",
        *studio_ui.generated_outputs(),
        # Each generated module is also a TypeScript input, so its compiled output is required too.
        *(
            assets / path.relative_to(studio / "src").with_suffix(".js")
            for path in studio_ui.generated_outputs()
        ),
    ]
    for path in outputs:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("y", encoding="utf-8")
    # Every output is newer than every input, and newer than this module (an input too).
    future = time.time_ns() + 10**10
    for path in outputs:
        os.utime(path, ns=(future, future))


def test_the_assets_are_current_when_every_output_is_newer(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _tree(tmp_path, monkeypatch)
    assert studio_ui.assets_are_current()


@pytest.mark.parametrize("index", range(5), ids=lambda index: f"input-{index}")
def test_a_changed_schema_or_generator_makes_the_assets_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, index: int
) -> None:
    _tree(tmp_path, monkeypatch)
    changed = studio_ui.generator_inputs()[index]
    later = time.time_ns() + 10**11
    os.utime(changed, ns=(later, later))
    assert not studio_ui.assets_are_current(), changed.name


def test_a_missing_generated_module_makes_the_assets_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _tree(tmp_path, monkeypatch)
    studio_ui.generated_outputs()[2].unlink()
    assert not studio_ui.assets_are_current()
