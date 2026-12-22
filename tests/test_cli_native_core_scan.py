# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check release worker features and the frame of a linked scan."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from smoke_test import assert_clean_frame, clean_typescript_project, cli
from test_cli_java_imports import project as java_project
from test_cli_native_core_scan_work import input_measurement

NATIVE = Path(__file__).resolve().parents[1] / "src" / "engine"


def test_input_measurement_accepts_a_linked_request(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "shop"
    java_project(root, "import shop.stock.Stock;")
    monkeypatch.setenv("RUST_TEST_THREADS", "1")
    measured = input_measurement(root, tmp_path / "roots.json")
    assert measured["files"] == measured["inputs"] == 3
    assert measured["charged"] == sum(path.stat().st_size for path in root.rglob("*.java"))


def test_clean_typescript_scan_has_the_exact_rule_set(release_core: Path, tmp_path: Path) -> None:
    clean_typescript_project(tmp_path)
    assert_clean_frame(
        cli("validate", "--root", str(tmp_path), "--json"),
        release_core.parent,
        language="typescript",
    )


@pytest.mark.parametrize("collector", ["typescript", "rust"])
def test_the_release_uses_the_collector_without_its_test_feature(collector: str) -> None:
    cargo = shutil.which("cargo")
    if cargo is None:
        pytest.skip("cargo is not installed")
    tree = subprocess.run(
        [cargo, "tree", "--locked", "--workspace", "-e", "features", "-i"]
        + [f"archkeel-{collector}-collector"],
        cwd=NATIVE,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    assert "archkeel-core" in tree
    assert 'feature "dump"' not in tree
