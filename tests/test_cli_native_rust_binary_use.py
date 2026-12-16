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
import subprocess
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from rust_repository import APP, CRATE_RULES, component, repository, rule, validate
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
        "crates/app/Cargo.toml": APP
        + '\n[package.metadata.archkeel]\ntest-features = ["fixture"]\n[features]\nfixture = []\n',
        "crates/base/src/lib.rs": "pub struct Used;\npub struct Unused;\npub struct TestOnly;\n",
        "crates/app/src/lib.rs": (
            "pub fn run() { let _ = base_crate::Used; }\n"
            "#[test] fn only_test() { let _ = base_crate::TestOnly; }\n"
            '#[cfg(feature = "fixture")] fn helper() { let _ = base_crate::TestOnly; }\n'
            'fn nested() { #[cfg(feature = "fixture")] let _ = base_crate::TestOnly; }\n'
            '#[cfg(any(feature = "fixture", missing_cfg))] fn still_unbuilt() {}\n'
        ),
    }
    root = repository(
        tmp_path,
        release_core,
        files,
        (base, component("app", "app", ("base",))),
        (*CRATE_RULES, rule("BOUNDARY", "interface_boundary")),
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    _rustc_accepts(root)
    subprocess.run(
        ["cargo", "check", "--locked", "--offline", "--features", "app/fixture"],
        cwd=root / "crates",
        capture_output=True,
        check=True,
    )
    result = validate(root)
    unknown = {
        gap["subject"].rsplit(":", 1)[-1]
        for gap in result["gaps"]
        if gap["kind"] == "interface.usage_unknown"
    }
    assert unknown == {"Unused", "TestOnly"}, result["gaps"]
    frame = result["frame"]
    causes = [
        cause
        for cause in frame["verification"]["access_causes"]
        if cause["example"]["reason"] == "written site does not resolve cross-component port"
    ]
    assert len(causes) == 1, causes
    assert causes[0]["count"] == 1, causes
    assert [site["line"] for site in causes[0]["locations"]] == [5], causes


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
