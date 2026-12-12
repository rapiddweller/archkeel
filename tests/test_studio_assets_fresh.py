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


def test_edit_catalogue_participates_in_studio_build() -> None:
    assert studio_ui.ROOT / "src/archkeel/cli/core_edit_schema.py" in studio_ui.generator_inputs()
    assert studio_ui.STUDIO / "src/model/writer-edit.ts" in studio_ui.generated_outputs()


@pytest.mark.parametrize(
    "index", range(len(studio_ui.generator_inputs())), ids=lambda index: f"input-{index}"
)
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


def test_sequential_generator_writes_do_not_make_fresh_assets_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Generator A writes, then B writes: A's file is older than B's. That is not stale."""
    _tree(tmp_path, monkeypatch)
    base = time.time_ns() + 10**10
    first, *_, last = studio_ui.generated_outputs()
    for step, path in enumerate(studio_ui.generated_outputs()):
        os.utime(path, ns=(base + step * 10**6, base + step * 10**6))
    # The compiled outputs come after the last generated file.
    compiled = [
        path
        for path in (tmp_path / "assets").rglob("*")
        if path.is_file() and path not in studio_ui.generated_outputs()
    ]
    for path in compiled:
        os.utime(path, ns=(base + 10**8, base + 10**8))
    assert first.stat().st_mtime_ns < last.stat().st_mtime_ns
    assert studio_ui.assets_are_current()


def test_a_generated_module_older_than_its_generator_is_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _tree(tmp_path, monkeypatch)
    generator = studio_ui.generator_inputs()[0]
    module = studio_ui.generated_outputs()[0]
    os.utime(generator, ns=(module.stat().st_mtime_ns + 10**9,) * 2)
    assert not studio_ui.assets_are_current()


def test_compiled_output_older_than_a_generated_module_is_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _tree(tmp_path, monkeypatch)
    module = studio_ui.generated_outputs()[1]
    os.utime(module, ns=(time.time_ns() + 10**12,) * 2)
    assert not studio_ui.assets_are_current()


def _fresh_run(monkeypatch: pytest.MonkeyPatch, root: Path) -> list[Path]:
    """Four tracked generated modules, and generators that always write the text `fresh`."""
    tracked = [root / name for name in ("a.ts", "b.ts", "c.ts", "d.ts")]
    monkeypatch.setattr(studio_ui, "generated_outputs", lambda: tracked)

    def generate(node: str, targets: list[Path]) -> None:
        for target in targets:
            target.write_text("fresh", encoding="utf-8")

    monkeypatch.setattr(studio_ui, "generate_into", generate)
    return tracked


def test_tracked_generated_modules_equal_to_a_fresh_run_are_current(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    for path in _fresh_run(monkeypatch, tmp_path):
        path.write_text("fresh", encoding="utf-8")
    assert studio_ui.stale_generated("node") == []


@pytest.mark.parametrize("change", ["edited", "missing"])
def test_a_tracked_generated_module_that_differs_from_its_generator_is_stale(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, change: str
) -> None:
    tracked = _fresh_run(monkeypatch, tmp_path)
    for path in tracked:
        path.write_text("fresh", encoding="utf-8")
    if change == "edited":
        tracked[2].write_text("fresh ", encoding="utf-8")
    else:
        tracked[2].unlink()
    assert studio_ui.stale_generated("node") == [tracked[2]]


def test_the_check_refuses_a_stale_generated_module(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    tracked = _fresh_run(monkeypatch, tmp_path)
    monkeypatch.setattr(studio_ui, "toolchain", lambda: ("node", []))
    monkeypatch.setattr(studio_ui, "ROOT", tmp_path)
    monkeypatch.setattr("sys.argv", ["studio_ui.py", "--check"])
    for path in tracked:
        path.write_text("old", encoding="utf-8")
    with pytest.raises(SystemExit, match="stale generated file: a.ts, b.ts, c.ts, d.ts"):
        studio_ui.main()
