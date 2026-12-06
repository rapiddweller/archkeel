# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Omitted syntax records and compiled items hold the rules that need them."""

from __future__ import annotations

import os
import subprocess
import tomllib
from pathlib import Path
from typing import Any

import pytest
from collector_wire import collect, request_bytes
from conftest import build_native_copy
from rust_repository import component, repository, rule, validate
from rustc_dev_support import DRIVER_TOOLCHAIN, needs_rustc_dev

# `app` has one `use` leaf, one qualified path, one macro call and one method call.
APP = (
    "use base_crate::make;\n"
    'pub fn run() { base_crate::make(); println!("x"); make(); "a".len(); }\n'
)
LOST = (
    "unextracted: 1 use, path or macro call node(s) of crates/app/src/lib.rs "
    "have no record and no gap"
)


@pytest.fixture(scope="session")
def dump_rust_binary(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The Rust collector built with the test-only `dump` feature, for its plants."""
    return build_native_copy(
        tmp_path_factory,
        "native-rust-dump",
        ("dump",),
        binary="archkeel-rust-collector",
        example="rust-facts-oracle",
    )


def _facts(root: Path, binary: Path, lib: str) -> dict[str, Any]:
    repository(root, binary, {"crates/app/src/lib.rs": lib})
    request = request_bytes(root, "native", roots=("crates",), language="rust", version="9.0.0")
    return collect(binary, request)


def _unextracted(facts: dict[str, Any]) -> list[str]:
    return [gap["title"] for gap in facts["coverage"]["gaps"] if "unextracted" in gap["title"]]


def test_a_doc_attribute_that_calls_a_macro_is_no_false_failure(
    tmp_path: Path, dump_rust_binary: Path
) -> None:
    # The macro call of `doc = include_str!(..)` is code that the scan reads: the count sees it.
    lib = '#![doc = include_str!("../README.md")]\n#[doc = concat!("a", "b")]\n' + APP
    facts = _facts(tmp_path, dump_rust_binary, lib)
    assert _unextracted(facts) == []


def test_an_extraction_that_loses_nothing_has_no_unextracted_gap(
    tmp_path: Path, dump_rust_binary: Path
) -> None:
    facts = _facts(tmp_path, dump_rust_binary, APP)
    assert facts["coverage"]["gaps"] == []
    assert facts["coverage"]["full_scope"]


@pytest.mark.parametrize(
    ("plant", "value"),
    [
        ("ARCHKEEL_PLANT_SKIP", "crates/app/src/lib.rs:0"),
        ("ARCHKEEL_PLANT_SKIP", "crates/app/src/lib.rs:1"),
        ("ARCHKEEL_PLANT_ARM", "crates/app/src/lib.rs:0"),
        ("ARCHKEEL_PLANT_ARM", "crates/app/src/lib.rs:1"),
        ("ARCHKEEL_PLANT_SCAN", "reference"),
        ("ARCHKEEL_PLANT_SCAN", "call"),
    ],
)
def test_a_node_that_the_collector_loses_is_a_gap_and_not_a_full_scope(
    tmp_path: Path,
    dump_rust_binary: Path,
    monkeypatch: pytest.MonkeyPatch,
    plant: str,
    value: str,
) -> None:
    monkeypatch.setenv(plant, value)
    facts = _facts(tmp_path, dump_rust_binary, APP)
    assert _unextracted(facts) == [LOST]
    assert not facts["coverage"]["full_scope"]


@pytest.fixture(scope="session")
def omission_driver_cache(tmp_path_factory: pytest.TempPathFactory, release_core: Path) -> Path:
    """Build a private driver that skips two named visitor entries."""
    cache = tmp_path_factory.mktemp("omission-driver")
    channel = tomllib.loads(DRIVER_TOOLCHAIN.read_text())["toolchain"]["channel"]
    prepared = subprocess.run(
        [release_core, "prepare-rustc-facts"],
        env={**os.environ, "ARCHKEEL_FACTS_CACHE": str(cache)},
        capture_output=True,
        text=True,
        timeout=120,
        check=True,
    )
    driver = cache / f"{channel}-{prepared.stdout.strip()}"
    visitor = driver / "src/written_visit.rs"
    text = visitor.read_text()
    for seam, owner, name in [
        ("walk_body(self, body);", "owner", "skip_body"),
        ("walk_trait_item(self, item);", "item.owner_id.def_id", "skip_item"),
    ]:
        line = f"        intravisit::{seam}"
        assert text.count(line) == 1
        plant = (
            f"        if self.tcx.opt_item_name({owner}.to_def_id())"
            f'.is_some_and(|name| name.as_str() == "{name}") {{\n'
        )
        text = text.replace(line, plant + "            return;\n        }\n" + line)
    visitor.write_text(text)
    subprocess.run(
        ["cargo", f"+{channel}", "build", "--release", "--locked"],
        cwd=driver,
        env={**os.environ, "CARGO_TARGET_DIR": str(driver / "target"), "RUSTC_BOOTSTRAP": "1"},
        timeout=120,
        check=True,
    )
    return cache


@needs_rustc_dev
@pytest.mark.parametrize(
    ("name", "source"),
    [
        (
            "skip_body",
            "pub struct App;\nimpl App { pub fn NAME() { base_crate::Service.ping(); } }",
        ),
        ("skip_item", "pub trait App {\n    fn NAME(_: base_crate::Service);\n}"),
    ],
    ids=["method-body", "method-declaration"],
)
def test_a_compiled_omission_is_a_scoped_gap(
    tmp_path: Path,
    release_core: Path,
    omission_driver_cache: Path,
    monkeypatch: pytest.MonkeyPatch,
    name: str,
    source: str,
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(omission_driver_cache))
    path = "crates/app/src/lib.rs"
    affected = rule(
        "APP-TO-BASE",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        include_type_checking=True,
    )
    other = rule(
        "BASE-TO-APP",
        "forbidden_dependency",
        source="native.base_crate",
        target="native.app",
        include_type_checking=True,
    )
    for method, expected in [("covered", "FAIL"), (name, "UNKNOWN")]:
        root = repository(
            tmp_path / method,
            release_core,
            {
                path: source.replace("NAME", method),
                "crates/base/src/lib.rs": "pub struct Service;\n"
                "impl Service { pub fn ping(&self) {} }",
            },
            components=(component("base", "base_crate"), component("app", "app")),
            rules=(affected, other),
            type_reach=False,
        )
        frame = validate(root)["frame"]
        assert frame["rules"]["APP-TO-BASE"][1] == expected, frame["rules"]
        assert frame["rules"]["BASE-TO-APP"][1] == "PASS", frame["rules"]
        if expected == "UNKNOWN":
            locations = {
                (frame["locations"][evidence]["path"], frame["locations"][evidence]["line"])
                for page in frame["explain"]["audit"]["pages"]
                for row in page
                if row["rule"] == "APP-TO-BASE"
                and row.get("written_cause") == "unvisited_compiled_item"
                for evidence in row["evidence"]
            }
            assert locations == {(path, 2)}
