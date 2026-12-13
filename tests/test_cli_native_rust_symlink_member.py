# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A workspace member that is a symlink stays in the scan (found 2026-12-08, before the cutover).

Cargo names the member through its link (`crates/zapp/src/lib.rs`); the scan lists the real file
(`crates/app/src/lib.rs`). Before the fix the driver wrote the link path, the scan found no such
file and dropped each fact: the forbidden edge of the member read PASS with no gap row. The fix has
two places: every file of the facts is the real path (`items::relative`), and the member directories
of the receipt list the real directory (`rustc_facts_members::members`). One verdict for each case.
"""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from rust_repository import component, repository, rule, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_non_member_crate import MARKED_MAIN, _app, _recommit

pytestmark = pytest.mark.skipif(
    shutil.which("cargo") is None or shutil.which("git") is None,
    reason="the scan needs cargo and git",
)

FORBID = rule(
    "FORBID",
    "forbidden_dependency",
    source="native.app",
    target="native.base_crate",
    indirect=False,
    include_type_checking=True,
)


def _frame(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    *,
    members: str,
    link: bool,
    source: str = "pub fn run() { base_crate::make(); }\n",
) -> dict:
    use_worker_facts_cache(tmp_path, monkeypatch)
    layout = {
        "crates/Cargo.toml": f"[workspace]\n{members}",
        "crates/app/Cargo.toml": _app('base-crate = { path = "../base" }\n'),
        "crates/app/src/lib.rs": source,
        "crates/app/src/main.rs": MARKED_MAIN,
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo", release_core, files=layout, components=parts, rules=(FORBID,)
    )
    if link:
        (root / "crates/zapp").symlink_to("app")
        subprocess.run(["git", "-C", str(root), "add", "-A"], check=True)
    _recommit(root)
    return validate(root)["frame"]


def _cited(frame: dict) -> set[tuple[str, int]]:
    return {
        (frame["locations"][key]["path"], frame["locations"][key]["line"])
        for row in frame["details"].get("FORBID", [])
        for key in row["evidence"]
    }


def test_a_symlink_member_of_an_excluded_crate_reads_the_forbidden_edge(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    members = 'members = ["base", "zapp"]\nexclude = ["app"]\n'
    frame = _frame(tmp_path, release_core, monkeypatch, members=members, link=True)
    assert frame["rules"]["FORBID"][1] == "FAIL", frame["rules"]
    assert ("crates/app/src/lib.rs", 1) in _cited(frame), _cited(frame)


def test_a_symlink_member_without_the_edge_is_decided_not_held(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    members = 'members = ["base", "zapp"]\nexclude = ["app"]\n'
    clean = "pub fn run() {}\n"
    frame = _frame(tmp_path, release_core, monkeypatch, members=members, link=True, source=clean)
    assert frame["rules"]["FORBID"][1] == "PASS", frame["rules"]


def test_a_member_that_is_no_symlink_reads_the_same_edge(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    frame = _frame(
        tmp_path, release_core, monkeypatch, members='members = ["base", "app"]\n', link=False
    )
    assert frame["rules"]["FORBID"][1] == "FAIL", frame["rules"]
    assert ("crates/app/src/lib.rs", 1) in _cited(frame), _cited(frame)


def test_a_symlink_member_of_a_directory_that_is_not_excluded_reads_the_edge(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    frame = _frame(
        tmp_path, release_core, monkeypatch, members='members = ["base", "zapp"]\n', link=True
    )
    assert frame["rules"]["FORBID"][1] == "FAIL", frame["rules"]
    assert ("crates/app/src/lib.rs", 1) in _cited(frame), _cited(frame)
