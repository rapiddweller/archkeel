# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A long MCP session hashes a settled file once and sees every later change (#2652)."""

from __future__ import annotations

import hashlib
import os
import time
from contextlib import AbstractContextManager
from io import BufferedReader
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel import explorer_files
from archkeel.cli import core_explorer_identity as identity
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.impact_git import open_regular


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
    return ProjectRoot.of(root.resolve(), None), binary


def _count_reads(monkeypatch: pytest.MonkeyPatch) -> list[Path]:
    reads: list[Path] = []
    real = identity._file_digest

    def spy(file: Path, info: os.stat_result | None = None) -> str:
        reads.append(file)
        return real(file, info)

    monkeypatch.setattr(identity, "_file_digest", spy)
    return reads


def test_settled_files_are_hashed_once(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    monkeypatch.setattr(identity, "_SETTLE_NS", -1)
    reads = _count_reads(monkeypatch)
    first = identity.fingerprint(project, binary)
    cold = len(reads)
    assert cold >= 3  # the config, a.py and the core binary
    assert identity.fingerprint(project, binary) == first
    assert len(reads) == cold


def test_a_rewrite_with_the_same_size_and_mtime_changes_the_identity(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    monkeypatch.setattr(identity, "_SETTLE_NS", -1)
    source = project.path / "a.py"
    before = identity.fingerprint(project, binary)
    stamp = source.stat()
    time.sleep(0.05)
    source.write_text("value = 2\n", encoding="utf-8")
    os.utime(source, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
    assert source.stat().st_size == stamp.st_size
    after = identity.fingerprint(project, binary)
    assert after[0].source != before[0].source
    assert after[1]["a.py"] == hashlib.sha256(b"value = 2\n").hexdigest()


def test_a_replaced_core_binary_changes_the_contract_identity(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    monkeypatch.setattr(identity, "_SETTLE_NS", -1)
    before = identity.fingerprint(project, binary)[0]
    time.sleep(0.05)
    binary.write_bytes(b"other-core-binary")
    assert identity.fingerprint(project, binary)[0].contract != before.contract


def test_a_young_file_is_hashed_again_on_every_call(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, binary = repo
    reads = _count_reads(monkeypatch)
    identity.fingerprint(project, binary)
    cold = len(reads)
    identity.fingerprint(project, binary)
    assert len(reads) == 2 * cold


def test_verified_search_bytes_are_reused_until_the_file_changes(
    repo: tuple[ProjectRoot, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, _ = repo
    monkeypatch.setattr(identity, "_SETTLE_NS", -1)
    opened: list[Path] = []

    def spy(file: Path, expected: os.stat_result) -> AbstractContextManager[BufferedReader]:
        opened.append(file)
        return open_regular(file, expected)

    monkeypatch.setattr(explorer_files, "open_regular", spy)
    source = project.path / "a.py"
    receipt = hashlib.sha256(source.read_bytes()).hexdigest()
    for _ in range(3):
        assert explorer_files.read_snapshot_bytes(project.path, "a.py", receipt) == b"value = 1\n"
    assert len(opened) == 1
    stamp = source.stat()
    time.sleep(0.05)
    source.write_text("value = 2\n", encoding="utf-8")
    os.utime(source, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
    with pytest.raises(ValueError, match="changed"):
        explorer_files.read_snapshot_bytes(project.path, "a.py", receipt)
