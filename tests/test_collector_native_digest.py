# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Issue #880: `ARCHKEEL_CODE_DIGEST` covers every source input of the native workspace.

Consumer: the host, which reads the digest of a reply to know which collector code made it and
to invalidate its caches. A source file that the digest misses lets a changed collector reuse a
stale result. The test builds copies of `native/`, so the repository's own `target/` is untouched.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
import tomllib
from collections.abc import Callable
from pathlib import Path

import pytest
from conftest import install_rust_toolchain
from frozen_native import frozen_root as frozen_root

ROOT = Path(__file__).parents[1]
PACKAGE = "archkeel-typescript-collector"

# Each test builds the workspace from nothing, and one build uses every core. On 4 workers at the
# same time the builds took 45 to 75 s each and slowed the whole job, so they share one worker.
pytestmark = pytest.mark.xdist_group("test_collector_native_digest.py")


def _require_cargo() -> None:
    cargo = shutil.which("cargo")
    if cargo is None:
        if os.environ.get("CI"):
            pytest.fail("CI must provide cargo for the native TypeScript collector tests.")
        pytest.skip("cargo is not installed; install Rust to test changes in native/.")
    # The builds below run on several workers at the same time and take no lock.
    install_rust_toolchain(cargo)


def _copy(source: Path, destination: Path) -> Path:
    """Copy the frozen `native/` into `destination`: no build output, no file in change."""
    shutil.copytree(source, destination, dirs_exist_ok=True, ignore=shutil.ignore_patterns(".git"))
    return destination / "src" / "engine"


@pytest.fixture
def workspace(tmp_path: Path, frozen_root: Path) -> Path:
    """A copy of `native/` for one test."""
    _require_cargo()
    return _copy(frozen_root, tmp_path)


def _digest(workspace: Path, features: tuple[str, ...] = ()) -> str:
    """Run the build script of the collector in `workspace` and return the digest that it emitted.

    Cargo hashes a path package by its path relative to the workspace root, so copies share one
    build directory. Each copy therefore gets its own target directory, or its fingerprints mix.
    `cargo check` stops after the message of the build script of the collector: the digest is
    known then, and the rest of the compile would test nothing about it.
    """
    command = [
        "cargo",
        "check",
        "--locked",
        "-p",
        PACKAGE,
        "--message-format=json",
        *(["--features", ",".join(features)] if features else []),
    ]
    with tempfile.TemporaryFile("w+") as errors:
        process = subprocess.Popen(
            command,
            cwd=workspace,
            env={**os.environ, "CARGO_TARGET_DIR": str(workspace.parent / "target")},
            stdout=subprocess.PIPE,
            stderr=errors,
            text=True,
        )
        assert process.stdout is not None
        digests: set[str] = set()
        for line in process.stdout:
            if not line.startswith("{"):
                continue
            message = json.loads(line)
            if (
                message.get("reason") == "build-script-executed"
                and PACKAGE in message["package_id"]
            ):
                digests.update(v for key, v in message["env"] if key == "ARCHKEEL_CODE_DIGEST")
                break
        process.terminate()
        process.wait()
        errors.seek(0)
        assert len(digests) == 1, errors.read()
    (digest,) = digests
    assert len(digest) == 64
    return digest


def test_an_unchanged_tree_keeps_its_digest(workspace: Path) -> None:
    first = _digest(workspace)
    second = _digest(workspace)
    assert first == second


def _edit_dependency_source(workspace: Path) -> None:
    identity = workspace / "facts/src/identity.rs"
    identity.write_text(identity.read_text() + "\n// digest test: an edit\n")


def _new_file_in_new_directory_of_dependency(workspace: Path) -> None:
    nested = workspace / "collection/wire/src/nested"
    nested.mkdir()
    (nested / "extra.rs").write_text("pub const EXTRA: u8 = 1;\n")


def _collector(workspace: Path) -> Path:
    members = tomllib.loads((workspace / "Cargo.toml").read_text())["workspace"]["members"]
    return workspace / next(member for member in members if member.endswith("/typescript"))


def _new_file_in_new_directory_of_collector(workspace: Path) -> None:
    nested = _collector(workspace) / "src/nested"
    nested.mkdir()
    (nested / "extra.rs").write_text("pub const EXTRA: u8 = 1;\n")


def _edit_grammar_c_source(workspace: Path) -> None:
    """AD-342: the vendored C parser of a grammar crate is a source input."""
    scanner = workspace / "collection/collectors/dart/grammar/vendor/src/scanner.c"
    scanner.write_text(scanner.read_text() + "\n/* digest test: an edit */\n")


def _edit_grammar_header(workspace: Path) -> None:
    header = workspace / "collection/collectors/dart/grammar/vendor/src/tree_sitter/alloc.h"
    header.write_text(header.read_text() + "\n/* digest test: an edit */\n")


def _edit_cargo_lock(workspace: Path) -> None:
    lock = workspace / "Cargo.lock"
    lock.write_text(lock.read_text() + "\n# digest test: an edit\n")


@pytest.mark.parametrize(
    "change",
    [
        _edit_dependency_source,
        _new_file_in_new_directory_of_dependency,
        _new_file_in_new_directory_of_collector,
        _edit_cargo_lock,
        _edit_grammar_c_source,
        _edit_grammar_header,
    ],
    ids=[
        "edit-dependency-source",
        "new-directory-dependency",
        "new-directory-collector",
        "edit-cargo-lock",
        "edit-grammar-c-source",
        "edit-grammar-header",
    ],
)
def test_a_source_change_changes_the_digest(
    workspace: Path, change: Callable[[Path], None]
) -> None:
    before = _digest(workspace)
    change(workspace)
    after = _digest(workspace)
    assert after != before


@pytest.mark.parametrize(
    "nested",
    [False, True],
    ids=["root-target", "nested-target"],
)
def test_a_source_in_a_target_directory_keeps_the_digest(
    tmp_path: Path, frozen_root: Path, nested: bool
) -> None:
    """Build output is not an input: a `target` directory at any depth is skipped.

    Two fresh builds, each with its own copy: a planted file changes nothing when the same
    source edit is present in both. A file planted into an unchanged copy would prove nothing,
    because cargo does not run the build script again for a path it did not watch.
    """
    _require_cargo()
    reference = _copy(frozen_root, tmp_path / "reference")
    _edit_dependency_source(reference)
    with_build_output = _copy(frozen_root, tmp_path / "with-build-output")
    _edit_dependency_source(with_build_output)
    path = (_collector(with_build_output) if nested else with_build_output) / "target/planted.rs"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("pub const PLANTED: u8 = 1;\n")
    assert _digest(with_build_output) == _digest(reference)
