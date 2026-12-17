# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A build directory that a test helper makes before cargo must not be counted as source."""

from __future__ import annotations

import json
from pathlib import Path

from core_support import ensure_target_dir
from corpus_support import commit_tree

from archkeel.exchange import native_scan

OVER_BUDGET = 1024**3 + 1


def _scan(core: Path, root: Path) -> dict[str, object]:
    request = {
        "protocol": native_scan.SCAN_PROTOCOL,
        "mode": "verification",
        "root": str(root),
        "config": "archkeel.toml",
    }
    stdout, _ = native_scan.exchange(str(core), "scan", json.dumps(request).encode())
    frame: dict[str, object] = json.loads(stdout)["frame"]
    return frame


def _project(root: Path) -> None:
    (root / "src").mkdir(parents=True)
    (root / "src" / "lib.rs").write_text("")
    (root / "Cargo.toml").write_text('[package]\nname = "p"\nversion = "0.0.0"\nedition = "2021"\n')
    config = '[scan]\nlanguage = "rust"\nroots = ["src"]\nnamespace = "p"\n'
    (root / "archkeel.toml").write_text(config)
    (root / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "p", "responsibilities": ["Hold p."]})
    )


def _fill(directory: Path) -> None:
    with (directory / "build-output.rs").open("wb") as handle:
        handle.truncate(OVER_BUDGET)


def test_the_target_directory_of_a_helper_is_tagged_and_not_counted(
    release_core: Path, tmp_path: Path
) -> None:
    _project(tmp_path)
    commit_tree(tmp_path)
    ensure_target_dir(tmp_path)
    _fill(tmp_path / "target")
    frame = _scan(release_core, tmp_path)
    assert frame["outcome"] == "completed", frame
    self_test = frame["self_test"]
    assert isinstance(self_test, dict)
    assert "request" in self_test["collect"], frame


def test_an_untagged_target_directory_is_refused_with_the_remedy(
    release_core: Path, tmp_path: Path
) -> None:
    _project(tmp_path)
    commit_tree(tmp_path)
    (tmp_path / "target").mkdir()
    _fill(tmp_path / "target")
    frame = _scan(release_core, tmp_path)
    assert frame["outcome"] == "refused", frame
    assert frame["refusal_kind"] == "unsupported"
    reason = frame["reason"]
    assert isinstance(reason, str) and "CACHEDIR.TAG" in reason
    assert "status" not in frame and "rules" not in frame


def test_a_helper_adds_the_tag_to_an_existing_untagged_directory(
    release_core: Path, tmp_path: Path
) -> None:
    _project(tmp_path)
    commit_tree(tmp_path)
    (tmp_path / "target").mkdir()
    ensure_target_dir(tmp_path)
    _fill(tmp_path / "target")
    frame = _scan(release_core, tmp_path)
    assert frame["outcome"] == "completed", frame
    self_test = frame["self_test"]
    assert isinstance(self_test, dict)
    assert "request" in self_test["collect"], frame
