# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler preparation and workspace membership share the pinned Cargo query."""

import tomllib
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_compiler_inputs import _observe_cargo
from test_cli_native_rust_compiler_inputs import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("configured", "allow_build", "manifest", "expected"),
    [
        (True, True, "locked", "PASS"),
        (True, False, "locked", "UNKNOWN"),
        (False, False, "locked", "PASS"),
        (True, True, "invalid", "UNKNOWN"),
        (False, False, "no-lock", "PASS"),
    ],
    ids=["build", "denied", "survey-only", "failed-query", "members-without-resolve"],
)
def test_one_pinned_member_query_per_manifest(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    configured: bool,
    allow_build: bool,
    manifest: str,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES if allow_build else (CRATE_RULES[0],),
        type_reach=configured,
    )
    lock = root / "crates/Cargo.lock"
    if manifest == "invalid":
        (root / "crates/Cargo.toml").write_text("[workspace\n")
    elif manifest == "no-lock":
        lock.rename(tmp_path / "original.lock")
    trace = _observe_cargo(tmp_path, monkeypatch)
    frame = validate(root, allow_build=allow_build)["frame"]
    assert frame["rules"]["ASSIGNED"][1] == expected, frame["rules"]
    if allow_build:
        assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
    lines = trace.read_text().splitlines()
    queries = [line for line in lines if line.startswith("metadata ")]
    statuses = [int(line.split()[1]) for line in lines if line.startswith("metadata-status ")]
    channel_file = Path(__file__).parents[1] / "native/rust-toolchain.toml"
    pin = tomllib.loads(channel_file.read_text())["toolchain"]["channel"]
    assert len(queries) == (1 if manifest == "invalid" else 2), queries
    assert queries[0].startswith(f"metadata rustup run {pin} cargo metadata "), queries
    assert {"--offline", "--locked", "--no-deps"} <= set(queries[0].split()), queries
    if manifest == "invalid":
        assert len(statuses) == 1 and statuses[0] != 0
        return
    assert queries[1].startswith("metadata cargo metadata "), queries
    assert {"--offline", "--locked", "--all-features"} <= set(queries[1].split()), queries
    assert "--no-deps" not in queries[1].split()
    assert len(statuses) == 2 and statuses[0] == 0
    assert (statuses[1] == 0) == (manifest == "locked"), (queries, statuses)
    if manifest == "no-lock":
        assert not lock.exists()
