# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A long MCP session hashes a settled file once and sees every later change (#2652)."""

from __future__ import annotations

import hashlib
import os
from contextlib import AbstractContextManager
from io import BufferedReader
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError
from archkeel.explorer.snapshot import core_explorer_identity as identity
from archkeel.explorer.source import files as explorer_files
from archkeel.explorer.source.impact_git import open_regular

_LATER = 2**62  # a clock far after every file change: every stamp is settled
_EARLIER = 0  # a clock before every file change: no stamp is settled


@pytest.fixture
def repo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> tuple[ProjectRoot, Path]:
    root = tmp_path / "repo"
    root.mkdir()
    (root / "archkeel.toml").write_text("[scan]\nlanguage = 'python'\n", encoding="utf-8")
    (root / "a.py").write_text("value = 1\n", encoding="utf-8")
    commit_tree(root)
    binary = tmp_path / "core"
    binary.write_bytes(b"fake-core-binary")
    monkeypatch.setattr(identity, "_DIGESTS", {})
    monkeypatch.setattr(explorer_files, "_VERIFIED", {})
    monkeypatch.setattr(explorer_files, "_VERIFIED_BYTES", 0)
    monkeypatch.setattr(identity, "_POSIX", True)
    monkeypatch.setattr(identity, "_now_ns", lambda: _LATER)
    return ProjectRoot.of(root.resolve(), None), binary


def _clock(monkeypatch: pytest.MonkeyPatch, now: int) -> None:
    monkeypatch.setattr(identity, "_now_ns", lambda: now)


def _count_reads(monkeypatch: pytest.MonkeyPatch) -> list[Path]:
    reads: list[Path] = []
    real = identity._file_digest

    def spy(file: Path, info: os.stat_result | None = None) -> str:
        reads.append(file)
        return real(file, info)

    monkeypatch.setattr(identity, "_file_digest", spy)
    return reads


def _count_opens(monkeypatch: pytest.MonkeyPatch) -> list[Path]:
    opened: list[Path] = []

    def spy(file: Path, expected: os.stat_result) -> AbstractContextManager[BufferedReader]:
        opened.append(file)
        return open_regular(file, expected)

    monkeypatch.setattr(explorer_files, "open_regular", spy)
    return opened


def _rewrite_same_size(source: Path, text: str) -> None:
    """Write other text of the same size and put the old mtime back. Only ctime can show it."""
    before = source.stat()
    for _ in range(10_000):  # a coarse file system clock can keep ctime for a few writes
        source.write_text(text, encoding="utf-8")
        os.utime(source, ns=(before.st_atime_ns, before.st_mtime_ns))
        if source.stat().st_ctime_ns != before.st_ctime_ns:
            break
    assert source.stat().st_size == before.st_size
    assert source.stat().st_mtime_ns == before.st_mtime_ns


def test_settled_files_are_hashed_once(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    reads = _count_reads(monkeypatch)
    first = identity.fingerprint(project, binary)
    cold = len(reads)
    assert cold >= 3  # the config, a.py and the core binary
    assert identity.fingerprint(project, binary) == first
    assert len(reads) == cold


def test_a_rewrite_with_the_same_size_and_mtime_changes_the_identity(
    repo: tuple[ProjectRoot, Path],
) -> None:
    project, binary = repo
    before = identity.fingerprint(project, binary)
    _rewrite_same_size(project.path / "a.py", "value = 2\n")
    after = identity.fingerprint(project, binary)
    assert after[0].source != before[0].source
    assert after[1]["a.py"] == hashlib.sha256(b"value = 2\n").hexdigest()


def test_a_replaced_core_binary_changes_the_contract_identity(
    repo: tuple[ProjectRoot, Path],
) -> None:
    project, binary = repo
    before = identity.fingerprint(project, binary)[0]
    _rewrite_same_size(binary, "other-core-binar")
    assert identity.fingerprint(project, binary)[0].contract != before.contract


def test_a_young_file_is_hashed_again_on_every_call(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    _clock(monkeypatch, _EARLIER)
    reads = _count_reads(monkeypatch)
    identity.fingerprint(project, binary)
    cold = len(reads)
    identity.fingerprint(project, binary)
    assert len(reads) == 2 * cold


def test_a_linked_parent_is_refused_for_every_file_of_the_directory(
    repo: tuple[ProjectRoot, Path],
) -> None:
    project, binary = repo
    (project.path / "src").mkdir()
    (project.path / "src" / "b.py").write_text("b = 1\n", encoding="utf-8")
    (project.path / "src" / "c.py").write_text("c = 1\n", encoding="utf-8")
    commit_tree(project.path)
    identity.fingerprint(project, binary)
    moved = project.path / "elsewhere"
    (project.path / "src").rename(moved)
    (project.path / "src").symlink_to(moved, target_is_directory=True)
    with pytest.raises(CoreError):
        identity.fingerprint(project, binary)


def test_a_non_posix_clock_never_caches_a_stamp(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    monkeypatch.setattr(identity, "_POSIX", False)
    reads = _count_reads(monkeypatch)
    identity.fingerprint(project, binary)
    cold = len(reads)
    identity.fingerprint(project, binary)
    assert len(reads) == 2 * cold
    opened = _count_opens(monkeypatch)
    receipt = hashlib.sha256(b"value = 1\n").hexdigest()
    for _ in range(2):
        assert explorer_files.read_snapshot_bytes(project.path, "a.py", receipt) == b"value = 1\n"
    assert len(opened) == 2
    assert explorer_files._VERIFIED == {}


def test_verified_search_bytes_are_reused_until_the_file_changes(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, _ = repo
    opened = _count_opens(monkeypatch)
    source = project.path / "a.py"
    receipt = hashlib.sha256(source.read_bytes()).hexdigest()
    for _ in range(3):
        assert explorer_files.read_snapshot_bytes(project.path, "a.py", receipt) == b"value = 1\n"
    assert len(opened) == 1
    _rewrite_same_size(source, "value = 2\n")
    with pytest.raises(ValueError, match="changed"):
        explorer_files.read_snapshot_bytes(project.path, "a.py", receipt)


def test_the_byte_cache_drops_everything_when_the_budget_is_full(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, _ = repo
    monkeypatch.setattr(explorer_files, "_VERIFIED_LIMIT", 15)
    (project.path / "b.py").write_text("b = 2\n", encoding="utf-8")
    first = hashlib.sha256(b"value = 1\n").hexdigest()  # 10 bytes
    second = hashlib.sha256(b"b = 2\n").hexdigest()  # 6 bytes
    explorer_files.read_snapshot_bytes(project.path, "a.py", first)
    assert explorer_files._VERIFIED_BYTES == 10
    explorer_files.read_snapshot_bytes(project.path, "b.py", second)
    assert list(explorer_files._VERIFIED) == [project.path / "b.py"]
    assert explorer_files._VERIFIED_BYTES == 6
