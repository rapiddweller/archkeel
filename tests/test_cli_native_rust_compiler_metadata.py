# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler preparation and workspace membership share one `cargo metadata` query per manifest."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_compiler_inputs import _observe_cargo
from test_cli_native_rust_compiler_inputs import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("allow_build", "manifest", "expected"),
    [
        (True, "locked", "PASS"),
        (False, "locked", "PASS"),
        (True, "invalid", "UNKNOWN"),
        (False, "no-lock", "PASS"),
    ],
    ids=["build", "survey-only", "failed-query", "members-without-resolve"],
)
def test_one_member_query_per_manifest(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    allow_build: bool,
    manifest: str,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES if allow_build else (CRATE_RULES[0],),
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
    workspace = (root / "crates").resolve()
    manifests = [workspace / "Cargo.toml"]
    if manifest == "invalid":
        # A failed workspace query cannot establish membership for nested manifests (AD-4445).
        manifests.extend([workspace / "app/Cargo.toml", workspace / "base/Cargo.toml"])
    members = queries if manifest == "invalid" else queries[:-1]
    paths = []
    for query in members:
        args, flag, path = query.partition(" --manifest-path ")
        assert flag and args.startswith("metadata cargo metadata "), query
        assert {"--offline", "--no-deps", "--format-version", "1"} <= set(args.split()), query
        paths.append(Path(path).resolve(strict=True))
    assert sorted(paths) == sorted(manifests), queries
    assert len(statuses) == len(queries), (queries, statuses)
    if manifest == "invalid":
        assert all(status != 0 for status in statuses), statuses
        return
    assert queries[1].startswith("metadata cargo metadata "), queries
    assert {"--offline", "--locked", "--all-features"} <= set(queries[1].split()), queries
    assert "--no-deps" not in queries[1].split()
    assert statuses[0] == 0
    assert (statuses[1] == 0) == (manifest == "locked"), (queries, statuses)
    if manifest == "no-lock":
        assert not lock.exists()
