# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-622: a binary target that uses its library is a use of a public entry.

The library root publishes `make` for the binary of its own package (AD-608), and the contract
lists it. The binary is a crate of its own in the component of the library. Its import crosses the
crate boundary, so the usage check counts it. A use in the library itself crosses no crate and
counts not, and an entry that nothing uses keeps `interface.usage_unknown`. rustc accepts each
plant.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from rust_repository import CRATE_RULES, component, repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev
from test_cli_native_rust_interface import _rustc_accepts

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

LIB = "mod inner;\npub use inner::make;\n"
INNER = "pub fn make() {}\n"
BINARY = "fn main() {\n    base_crate::make();\n}\n"
INTERNAL = "mod inner;\npub use inner::make;\npub fn twice() {\n    crate::make();\n}\n"
ENTRY = "native.base_crate:make"
# (name, library root, binary, the entry has a usage gap)
PLANTS = [
    ("a binary of the package uses the entry", LIB, BINARY, False),
    ("nothing uses the entry", LIB, None, True),
    ("only the library itself uses the entry", INTERNAL, None, True),
]


def _result(root: Path, binary: Path, files: dict[str, str]) -> dict[str, Any]:
    base = {**component("base", "base_crate"), "public": [ENTRY]}
    rules = (rule("BOUNDARY", "interface_boundary"),)
    repository(root, binary, files, (base, component("app", "app", ("base",))), rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.14.0"
    path.write_text(json.dumps(contract, indent=2))
    commit_tree(root)
    _rustc_accepts(root)
    return validate(root)


@pytest.mark.parametrize(("name", "lib", "main", "gap"), PLANTS)
def test_a_binary_of_the_package_is_a_use_of_the_entry(
    core_binary: Path, tmp_path: Path, name: str, lib: str, main: str | None, gap: bool
) -> None:
    files = {
        "crates/base/src/lib.rs": lib,
        "crates/base/src/inner.rs": INNER,
        "crates/app/src/lib.rs": "pub fn run() {}\n",
    }
    if main is not None:
        files["crates/base/src/main.rs"] = main
    result = _result(tmp_path, core_binary, files)
    usage = [g for g in result["gaps"] if g["kind"] == "interface.usage_unknown"]
    assert bool(usage) == gap, (name, usage)
    assert not usage or ENTRY in usage[0]["subject"] + usage[0]["reason"], usage
    # No import crosses the components: the rule has no violation, the entry only a usage gap.
    assert statuses(result)["BOUNDARY"] == "PASS", (name, result["gaps"])


@needs_rustc_dev
def test_written_sites_count_only_production_uses(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    names = ("Used", "Unused", "TestOnly")
    base = {
        **component("base", "base_crate"),
        "public": [f"native.base_crate:{name}" for name in names],
    }
    files = {
        "crates/base/src/lib.rs": "pub struct Used;\npub struct Unused;\npub struct TestOnly;\n",
        "crates/app/src/lib.rs": (
            "pub fn run() { let _ = base_crate::Used; }\n"
            "#[test] fn only_test() { let _ = base_crate::TestOnly; }\n"
        ),
    }
    root = repository(
        tmp_path,
        release_core,
        files,
        (base, component("app", "app", ("base",))),
        (*CRATE_RULES, rule("BOUNDARY", "interface_boundary")),
        type_reach=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    _rustc_accepts(root)
    result = validate(root)
    unknown = {
        gap["subject"].rsplit(":", 1)[-1]
        for gap in result["gaps"]
        if gap["kind"] == "interface.usage_unknown"
    }
    assert unknown == {"Unused", "TestOnly"}, result["gaps"]


@needs_rustc_dev
def test_written_field_operations_count_only_production_uses(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    base = {
        **component("base", "base_crate"),
        "public": [
            "native.base_crate:Used",
            "native.base_crate:TestOnly",
            "native.base_crate:make",
            "native.base_crate:make_test",
        ],
    }
    files = {
        "crates/base/src/lib.rs": (
            "pub struct Used { pub field: u8 }\npub struct TestOnly { pub field: u8 }\n"
            "pub fn make() -> Used { Used { field: 1 } }\n"
            "pub fn make_test() -> TestOnly { TestOnly { field: 1 } }\n"
        ),
        "crates/app/src/lib.rs": (
            "pub fn run() -> u8 { base_crate::make().field }\n"
            "#[test] fn only_test() { let _ = base_crate::make_test().field; }\n"
        ),
    }
    root = repository(
        tmp_path,
        release_core,
        files,
        (base, component("app", "app", ("base",))),
        (*CRATE_RULES, rule("BOUNDARY", "interface_boundary")),
        type_reach=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    _rustc_accepts(root)
    result = validate(root)
    unknown = {
        gap["subject"].rsplit(":", 1)[-1]
        for gap in result["gaps"]
        if gap["kind"] == "interface.usage_unknown"
    }
    assert "Used" not in unknown, result["gaps"]
    assert "TestOnly" in unknown, result["gaps"]


@needs_rustc_dev
@pytest.mark.parametrize(
    ("extra_exports", "held"),
    [
        pytest.param("", set(), id="single-publication"),
        pytest.param("pub type LiveAlias = Live;", {"Live"}, id="plain-alias"),
        pytest.param(
            "pub type LiveAlias = <() as Provider>::Output;", {"Live"}, id="projected-alias"
        ),
        pytest.param(
            "pub type LiveAlias<T: Provider> = <T as Provider>::Output;",
            {"Live", "OtherSame"},
            id="unresolved-projection",
        ),
        pytest.param("pub type Number = u32;", set(), id="non-receiver-alias"),
    ],
)
def test_compiler_counts_a_receiver_through_its_only_publication(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    extra_exports: str,
    held: set[str],
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    names = ("Live", "TestOnly", "Unused", "Same", "OtherSame", "Ambiguous", "Alias", "Erased")
    base = {
        **component("base", "base_crate"),
        "public": ["native.base_crate:make"] + [f"native.base_crate:{name}" for name in names],
    }
    files = {
        "crates/base/src/lib.rs": """
mod inner;
mod other;
pub use inner::{Ambiguous, Erased, Live, Same, TestOnly, Unused};
pub use inner::Ambiguous as Alias;
pub use other::Same as OtherSame;
pub fn make() -> inner::Factory { inner::Factory }
pub trait Provider { type Output; }
impl Provider for () { type Output = Live; }
"""
        + extra_exports,
        "crates/base/src/inner.rs": """
pub struct Ambiguous;
pub struct Erased;
pub struct Live;
pub struct Same;
pub struct TestOnly;
pub struct Unused;
impl Ambiguous { pub fn read(&self) {} }
impl Live { pub fn read(&self) {} }
impl TestOnly { pub fn read(&self) {} }
pub trait Read { fn read(&self); }
impl Read for Erased { fn read(&self) {} }
pub struct Factory;
impl Factory {
    pub fn live(&self) -> Live { Live }
    pub fn test_only(&self) -> TestOnly { TestOnly }
    pub fn other(&self) -> crate::OtherSame { crate::OtherSame }
    pub fn ambiguous(&self) -> Ambiguous { Ambiguous }
    pub fn erased(&self) -> Box<dyn Read> { Box::new(Erased) }
}
""",
        "crates/base/src/other.rs": "pub struct Same;\nimpl Same { pub fn read(&self) {} }\n",
        "crates/app/src/lib.rs": """
use base_crate::make;
pub fn run() {
    let inferred = make().live();
    inferred.read();
    make().other().read();
    make().ambiguous().read();
    make().erased().read();
}
#[test]
fn test_only() { make().test_only().read(); }
""",
    }
    root = repository(
        tmp_path,
        release_core,
        files,
        (base, component("app", "app", ("base",))),
        (*CRATE_RULES, rule("BOUNDARY", "interface_boundary")),
        type_reach=True,
    )
    _rustc_accepts(root)
    result = validate(root)
    unknown = {
        gap["subject"].rsplit(":", 1)[-1]
        for gap in result["gaps"]
        if gap["kind"] == "interface.usage_unknown"
    }
    expected = {"Ambiguous", "Alias", "Erased", "Same", "TestOnly", "Unused"} | held
    assert unknown == expected, result["gaps"]
