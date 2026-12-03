# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2010: exclude generated registration reach only for a test-excluding scan."""

import json
from pathlib import Path

import pytest
from rust_repository import repository, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

APP_SOURCE = """
mod bridge;
pub mod caller;
pub mod capture;
pub mod error_site;
pub mod error_type;
#[cfg(any(test, feature = "harness"))]
pub mod test_helper;
#[cfg(feature = "harness")]
pub mod harness_entry;

#[cfg(test)]
mod tests {
    #[test]
    fn registered() {
        assert_eq!(super::caller::run(), 7);
        assert_eq!(super::error_site::run(), "local error");
        assert_eq!(super::capture::DROPS.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(super::error_type::DROPS.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(super::test_helper::run(), 3);
    }
}
"""
CAPTURE = """
use std::sync::atomic::{AtomicUsize, Ordering};
pub static DROPS: AtomicUsize = AtomicUsize::new(0);
pub struct Capture;
impl Capture {
    fn result(&self) -> u32 { 7 }
}
impl Drop for Capture {
    fn drop(&mut self) { DROPS.fetch_add(1, Ordering::Relaxed); }
}
pub fn make() -> impl FnOnce() -> u32 {
    let value = Capture;
    move || value.result()
}
"""
ERROR = """
use std::sync::atomic::{AtomicUsize, Ordering};
pub static DROPS: AtomicUsize = AtomicUsize::new(0);
#[derive(Debug)]
pub struct LocalError;
impl std::fmt::Display for LocalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("local error")
    }
}
impl std::error::Error for LocalError {}
impl Drop for LocalError {
    fn drop(&mut self) { DROPS.fetch_add(1, Ordering::Relaxed); }
}
"""
CONTROLS = (
    ("CALLBACK", "caller", "capture"),
    ("ERROR", "error_site", "error_type"),
    ("HELPER", "harness_entry", "test_helper"),
)


def registration_units(cache: Path, excluded: bool) -> list[tuple[bool, str, bool]]:
    units = []
    for path in cache.glob("work/*/*/raw/app-*.jsonl"):
        header, names, *records = map(json.loads, path.read_text().splitlines())
        if header.get("exclude_test_registrations", False) == excluded:
            table = names["v"]
            units.append((header["test"], header["cfg"], "test::types::TestFn" in table))
            if header["test"] and excluded:
                [registration] = [row for row in records if row["k"] == "test_registration"]
                assert table[registration["unit"]] == header["unit"]
                assert table[registration["file"]] == "crates/app/src/lib.rs"
                assert table[registration["item"]].startswith("app::tests::registered")
                assert table[registration["wrapper"]].endswith("::{closure#0}")
    return sorted(units)


def test_a_reexported_harness_keeps_the_unit_conservative(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cache = tmp_path / "facts"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": """
#![cfg_attr(test, feature(custom_test_frameworks))]
#![cfg_attr(test, reexport_test_harness_main = "run_tests")]
#[test]
fn registered() {}
""",
        },
        type_reach=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    frame = validate(root)["frame"]
    assert not any(
        "type-reach facts are unavailable" in g["reason"] for g in frame["collection_gaps"]
    )
    test_units = 0
    for path in cache.glob("work/*/*/raw/app-*-test.jsonl"):
        header, names, *records = map(json.loads, path.read_text().splitlines())
        assert header["test"] and header["exclude_test_registrations"]
        bindings = {
            names["v"][name]
            for record in records
            if record["k"] == "door_bindings"
            for name, _, exposed in record["bindings"]
            if exposed
        }
        assert {"run_tests", "registered"} <= bindings
        assert not any(record["k"] == "test_registry" for record in records)
        test_units += 1
    assert test_units == 3
