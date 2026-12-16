# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""`--output FILE` writes safely: one regular file, replaced whole or not at all.

This keeps the guarantees that the retired report-file tests stated for the same function.
"""

from __future__ import annotations

import os
from pathlib import Path

import pytest

from archkeel.exchange import core_output
from archkeel.exchange.core_output import write_output


def _left_over(folder: Path) -> list[str]:
    return sorted(name for name in os.listdir(folder) if name.startswith(".archkeel-"))


def test_a_report_file_is_replaced_whole_and_leaves_no_temporary_file(tmp_path: Path) -> None:
    target = tmp_path / "report.json"
    target.write_bytes(b"old")
    write_output(target, b"new")
    assert target.read_bytes() == b"new" and _left_over(tmp_path) == []


def test_a_failed_write_keeps_the_old_file_and_removes_the_temporary_file(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    target = tmp_path / "report.json"
    target.write_bytes(b"old")

    def broken(_descriptor: int) -> None:
        raise OSError("disk full")

    monkeypatch.setattr(core_output.os, "fsync", broken)
    with pytest.raises(OSError, match="disk full"):
        write_output(target, b"new")
    assert target.read_bytes() == b"old" and _left_over(tmp_path) == []


def test_a_directory_or_a_link_as_target_is_refused_and_nothing_is_written(tmp_path: Path) -> None:
    folder = tmp_path / "folder"
    folder.mkdir()
    with pytest.raises(OSError, match="regular file"):
        write_output(folder, b"x")
    kept = tmp_path / "kept.txt"
    kept.write_bytes(b"kept")
    link = tmp_path / "link.json"
    link.symlink_to(kept)
    with pytest.raises(OSError, match="regular file"):
        write_output(link, b"x")
    assert kept.read_bytes() == b"kept" and link.is_symlink() and _left_over(tmp_path) == []


def test_a_missing_folder_is_refused(tmp_path: Path) -> None:
    with pytest.raises(OSError, match="cannot open report parent directory"):
        write_output(tmp_path / "missing" / "report.json", b"x")
