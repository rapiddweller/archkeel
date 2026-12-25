# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1095: the bundled core is checked again just before it starts."""

import hashlib
import os
import sys
import sysconfig
import warnings
from collections.abc import Callable
from pathlib import Path
from typing import BinaryIO

import pytest
from core_support import run
from rust_repository import repository

from archkeel.cli import core_only
from archkeel.exchange import core_binary
from archkeel.exchange.core_binary import confirm, locate_core
from archkeel.exchange.core_json import CoreError
from archkeel.exchange.native_scan import exchange

EXE = sysconfig.get_config_var("EXE") or ""
SCRIPT = b"#!/bin/sh\nexit 0\n"
CHANGED = b"#!/bin/sh\nexit 1\n"


def bundle(package: Path, content: bytes = SCRIPT) -> Path:
    native = package / "_native"
    native.mkdir(parents=True)
    binary = native / f"archkeel-core{EXE}"
    binary.write_bytes(content)
    binary.chmod(0o755)
    binary.with_name(binary.name + ".sha256").write_text(
        hashlib.sha256(content).hexdigest(), encoding="ascii"
    )
    return binary


def test_a_bundled_core_that_changes_after_the_lookup_is_refused_at_the_start(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    binary = bundle(tmp_path / "package")
    assert locate_core(tmp_path / "package") == binary
    root = repository(tmp_path / "project", binary)

    def changed_after_the_lookup() -> Path:
        binary.write_bytes(b"#!/bin/sh\necho changed\n")
        return binary

    monkeypatch.setattr(core_only, "locate_core", changed_after_the_lookup)
    code, result = run("validate", "--root", str(root))
    # AD-735: a refusal has no verdict, so its status is null.
    assert code == 2 and result["status"] is None
    assert "digest does not match" in result["refusal"]["message"], result


def test_confirm_refuses_a_bundled_core_whose_digest_file_is_gone(tmp_path: Path) -> None:
    binary = bundle(tmp_path / "package")
    binary.with_name(binary.name + ".sha256").unlink()
    with pytest.raises(CoreError, match="missing"):
        confirm(binary)


def test_confirm_leaves_a_checkout_binary_alone(tmp_path: Path) -> None:
    binary = tmp_path / "target" / "release" / f"archkeel-core{EXE}"
    binary.parent.mkdir(parents=True)
    binary.write_bytes(b"not checked")
    confirm(binary)


@pytest.fixture
def reads(monkeypatch: pytest.MonkeyPatch) -> list[str]:
    """Each full read of a binary. A binary counts as settled as soon as it is written."""
    seen: list[str] = []
    real = hashlib.file_digest

    def spy(stream: BinaryIO, name: str) -> "hashlib._Hash":
        seen.append(name)
        return real(stream, name)

    monkeypatch.setattr(core_binary, "_SETTLED_NS", -1_000_000_000)
    monkeypatch.setattr(core_binary.hashlib, "file_digest", spy)
    return seen


posix_state = pytest.mark.skipif(os.name == "nt", reason="Windows reads the binary each time")


@posix_state
def test_an_unchanged_core_is_read_once(tmp_path: Path, reads: list[str]) -> None:
    binary = bundle(tmp_path / "package")
    assert locate_core(tmp_path / "package") == binary
    confirm(binary)
    confirm(binary)
    assert len(reads) == 1


def _write_in_place(binary: Path) -> None:
    binary.write_bytes(CHANGED)


def _replace(binary: Path) -> None:
    other = binary.with_name("other")
    other.write_bytes(CHANGED)
    other.replace(binary)


@pytest.mark.parametrize("change", [_write_in_place, _replace])
def test_a_core_that_changes_in_a_session_is_refused_with_the_same_size_and_time(
    tmp_path: Path, reads: list[str], change: Callable[[Path], None]
) -> None:
    binary = bundle(tmp_path / "package")
    confirm(binary)
    before = binary.stat()
    change(binary)
    os.utime(binary, ns=(before.st_atime_ns, before.st_mtime_ns))
    after = binary.stat()
    assert (after.st_size, after.st_mtime_ns) == (before.st_size, before.st_mtime_ns)
    for _ in range(2):
        with pytest.raises(CoreError, match="digest does not match"):
            confirm(binary)


def test_a_core_and_its_digest_can_be_replaced_in_a_session(
    tmp_path: Path, reads: list[str]
) -> None:
    binary = bundle(tmp_path / "package")
    confirm(binary)
    _replace(binary)
    digest = hashlib.sha256(CHANGED).hexdigest()
    binary.with_name(binary.name + ".sha256").write_text(digest, encoding="ascii")
    confirm(binary)
    binary.unlink()
    with pytest.raises(CoreError, match="missing"):
        confirm(binary)


def test_a_core_that_was_just_written_is_read_each_time(
    tmp_path: Path, reads: list[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_binary, "_SETTLED_NS", 3_600_000_000_000)
    binary = bundle(tmp_path / "package")
    confirm(binary)
    confirm(binary)
    assert len(reads) == 2


def test_a_file_state_that_can_hide_a_write_is_not_used(
    tmp_path: Path, reads: list[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_binary, "_STATE_SHOWS_A_WRITE", False)
    binary = bundle(tmp_path / "package")
    confirm(binary)
    confirm(binary)
    assert len(reads) == 2


@pytest.mark.skipif(os.name == "nt", reason="the test core is a POSIX shell script")
def test_an_unchanged_bundled_core_starts(tmp_path: Path) -> None:
    binary = bundle(tmp_path / "package")
    assert exchange(str(binary), "scan", b"{}") == (b"", 0)


def test_exchange_closes_its_streams_on_success_and_limit() -> None:
    args = ("import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())",)
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always", ResourceWarning)
        assert exchange(sys.executable, "-c", b"test", arguments=args) == (b"test", 0)
        with pytest.raises(CoreError, match="output byte limit"):
            exchange(sys.executable, "-c", b"test", arguments=args, max_output_bytes=1)
    assert not [w for w in caught if w.category is ResourceWarning]
