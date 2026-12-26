# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3066: a Rust scan names each test source that it leaves out (AD-4099)."""

import shutil
from pathlib import Path

import pytest
from rust_repository import APP, repository, rule, validate

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="the core reads Cargo")

USE = "fn f() { base_crate::make(); }\n"
BAN = rule(
    "BAN",
    "forbidden_dependency",
    source="native.app",
    source_match="prefix",
    target="native.base_crate",
    target_match="prefix",
    include_type_checking=True,
)
TEST_SOURCES = {
    "crates/app/benches/speed.rs": "fn main() { base_crate::make(); }\n",
    "crates/app/checks/own.rs": USE,
    "crates/app/examples/show.rs": "fn main() { base_crate::make(); }\n",
    "crates/app/src/unit.rs": USE,
    "crates/app/tests/common/mod.rs": USE,
    "crates/app/tests/it.rs": f"mod common;\n{USE}",
}


def test_each_left_out_test_source_is_named(tmp_path: Path, core_binary: Path) -> None:
    files = {
        "crates/app/Cargo.toml": f'{APP}[[test]]\nname = "own"\npath = "checks/own.rs"\n',
        "crates/app/src/lib.rs": "pub fn run() {}\n#[cfg(test)]\nmod unit;\n",
        **TEST_SOURCES,
    }
    frame = validate(repository(tmp_path, core_binary, files, rules=(BAN,)))["frame"]
    assert frame["excluded_sources"] == list(TEST_SOURCES)
    (coverage,) = frame["coverage"]
    assert not set(TEST_SOURCES) & set(coverage["selected_files"])
    # Verification checks production sources only, so the use in a test decides nothing.
    assert frame["rules"]["BAN"][1] == "PASS", frame["rule_holds"]


def test_a_scan_without_test_sources_names_none(tmp_path: Path, core_binary: Path) -> None:
    frame = validate(repository(tmp_path, core_binary, rules=(BAN,)), allow_build=False)["frame"]
    assert "excluded_sources" not in frame
