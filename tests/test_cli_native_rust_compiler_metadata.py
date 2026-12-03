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
    ("configured", "allow_build", "invalid_manifest", "expected"),
    [
        (True, True, False, "PASS"),
        (True, False, False, "UNKNOWN"),
        (False, False, False, "PASS"),
        (True, True, True, "UNKNOWN"),
    ],
    ids=["build", "denied", "survey-only", "failed-query"],
)
def test_one_pinned_member_query_per_manifest(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    configured: bool,
    allow_build: bool,
    invalid_manifest: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES if allow_build else (CRATE_RULES[0],),
        type_reach=configured,
    )
    if invalid_manifest:
        (root / "crates/Cargo.toml").write_text("[workspace\n")
    trace = _observe_cargo(tmp_path, monkeypatch)
    frame = validate(root, allow_build=allow_build)["frame"]
    assert frame["rules"]["ASSIGNED"][1] == expected, frame["rules"]
    if allow_build:
        assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
    queries = [line for line in trace.read_text().splitlines() if line.startswith("metadata ")]
    channel_file = Path(__file__).parents[1] / "native/rust-toolchain.toml"
    pin = tomllib.loads(channel_file.read_text())["toolchain"]["channel"]
    assert len(queries) == 1, queries
    assert queries[0].startswith(f"metadata rustup run {pin} cargo metadata "), queries
    assert {"--offline", "--locked", "--no-deps"} <= set(queries[0].split()), queries
