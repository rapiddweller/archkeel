# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-4099: verification excludes both harnesses. The code index still builds them."""

import json
from pathlib import Path

import pytest
from discovery_support import discover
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


@pytest.mark.parametrize("reexported", [False, True], ids=["standard", "reexported"])
def test_only_the_code_index_builds_the_test_harness(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, reexported: bool
) -> None:
    cache = tmp_path / "facts"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    attributes = (
        "#![cfg_attr(test, feature(custom_test_frameworks))]\n"
        '#![cfg_attr(test, reexport_test_harness_main = "run_tests")]\n'
        if reexported
        else ""
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": attributes + "#[test]\nfn registered() {}\n",
        },
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    frame = validate(root)["frame"]
    assert not any(
        "type-reach facts are unavailable" in g["reason"] for g in frame["collection_gaps"]
    )
    configurations = []
    for path in cache.glob("work-v2/*/*/raw/app-*.jsonl"):
        header, names, *records = map(json.loads, path.read_text().splitlines())
        configurations.append(header["cfg"])
        assert not header["test"] and header["exclude_test_registrations"]
        assert "registered" not in names["v"]
        assert not any(row["k"] in {"test_registry", "test_registration"} for row in records)
    assert sorted(configurations) == ["all-features", "default", "no-default-features"]

    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    discover(root, release_core, code_index=True)
    [receipt] = cache.glob("work-v2/*/default/raw/app-*-test.jsonl")
    header, names, *records = map(json.loads, receipt.read_text().splitlines())
    assert header["test"] and not header["exclude_test_registrations"]
    bindings = {
        names["v"][binding[0]]
        for row in records
        if row["k"] == "door_bindings" and names["v"][row["file"]] == "crates/app/src/lib.rs"
        for binding in row["bindings"]
    }
    assert "registered" in bindings
    assert bindings & {"main", "run_tests"} == {"run_tests" if reexported else "main"}
