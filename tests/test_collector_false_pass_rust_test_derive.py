# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2140: a test-only derive is not a production implementation anchor."""

import json
import subprocess
from pathlib import Path

import pytest
from core_support import runtime_statuses
from rust_repository import APP, assert_open_pair, repository, rule, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

SOURCE = "native.app.caller"
TARGET = "native.app.owner"
OWNER = "crates/app/src/owner.rs"
TEST_DERIVE = "#[cfg_attr(test, derive(Debug))]"


@pytest.mark.parametrize(
    ("attribute", "other_derive", "conditional_file", "expected"),
    [
        (TEST_DERIVE, False, False, "PASS"),
        ('#[cfg_attr(any(test, feature = "hot"), derive(Debug))]', False, False, "UNKNOWN"),
        (TEST_DERIVE, True, False, "UNKNOWN"),
        (TEST_DERIVE, False, True, "UNKNOWN"),
    ],
    ids=["test-only", "active-feature", "mixed-file", "unread-file"],
)
def test_a_test_derive_needs_a_production_read_in_every_build(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    attribute: str,
    other_derive: bool,
    conditional_file: bool,
    expected: str,
) -> None:
    cache = tmp_path / "facts"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    owner_gate = '#[cfg(any(test, feature = "hot"))]\n' if conditional_file else ""
    production_gate = '#[cfg(feature = "hot")]\n' if conditional_file else ""
    other = "#[derive(Debug)] pub struct Other;\n" if other_derive else ""
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/Cargo.toml": APP + "\n[features]\nhot = []\n",
            "crates/app/src/lib.rs": (
                f"pub mod caller;\npub mod bridge;\n{owner_gate}pub mod owner;\n"
            ),
            "crates/app/src/caller.rs": (
                f"{production_gate}pub fn retain() {{\n"
                "    std::hint::black_box(crate::bridge::make());\n}\n"
            ),
            "crates/app/src/bridge.rs": (
                f"{production_gate}pub fn make() -> crate::owner::S {{ crate::owner::S }}\n"
            ),
            OWNER: (
                f"{attribute}\npub struct S;\n\n{other}"
                '#[test] fn formats() { assert_eq!(format!("{:?}", S), "S"); }\n'
            ),
        },
        rules=(
            rule(
                "NO-REACH",
                "forbidden_dependency",
                source=SOURCE,
                target=TARGET,
                include_type_checking=True,
            ),
        ),
        type_reach=True,
    )
    subprocess.run(
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--all-features",
            "--target-dir",
            str(tmp_path / "oracle-target"),
        ],
        cwd=root / "crates",
        capture_output=True,
        check=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    result = validate(root)
    frame = result["frame"]
    assert runtime_statuses(result)["NO-REACH"] == expected, frame["collection_gaps"]
    if expected == "UNKNOWN":
        assert_open_pair(frame, "NO-REACH", SOURCE, TARGET)
    production_reads = set()
    for path in cache.glob("work/*/*/raw/app-*.jsonl"):
        with path.open() as stream:
            build = json.loads(stream.readline())
        if not build["test"]:
            production_reads.add(OWNER in dict(build["files"]))
    assert production_reads == ({True, False} if conditional_file else {True})
