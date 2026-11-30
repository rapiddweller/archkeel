# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1970: a Debug root can close only if every build proves its formatter tree."""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import runtime_status
from rust_repository import APP, assert_open_pair, repository, rule, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

SOURCE = "native.app.caller"
TARGET = "native.app.item_fmt"
RULE = rule(
    "NO-ITEM-FORMAT",
    "forbidden_dependency",
    source=SOURCE,
    target=TARGET,
    include_type_checking=True,
)
PREFIX = """use std::fmt;
#[derive(Debug)]
pub struct Concrete(pub u32);
"""
FORMATTING = """pub fn render(value: Concrete) -> String { format!("{value:?}") }
pub fn token() -> u32 { crate::bridge::TOKEN }
"""
LITERAL = """pub struct Literal;
impl fmt::Debug for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("literal") }
}
#[derive(Debug)]
pub struct Packet(pub Literal);
pub fn packet(value: Packet) -> String { format!("{value:?}") }
"""
CONTROLS = {
    "external-box": 'pub fn run(value: Box<dyn fmt::Debug>) -> String { format!("{value:?}") }',
    "drop": "pub fn run(value: Box<dyn fmt::Debug>) { drop(value); }",
    "dyn-reference": 'pub fn run(value: &dyn fmt::Debug) -> String { format!("{value:?}") }',
    "two-instances": """
pub fn show<T: fmt::Debug>(value: T) -> String { format!("{value:?}") }
pub fn run(value: Concrete) -> (String, String) { (show(value), show(1u8)) }
""",
    "nested-erasure": """
pub struct Indirect(pub Box<dyn fmt::Debug>);
impl fmt::Debug for Indirect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{:?}", self.0) }
}
pub fn run(value: Indirect) -> String { format!("{value:?}") }
""",
    "callback": """
pub struct Callback(pub fn() -> u32);
impl fmt::Debug for Callback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", (self.0)()) }
}
#[derive(Debug)]
pub struct Packet(pub Callback);
pub fn run(value: Packet) -> String { format!("{value:?}") }
""",
    "feature-field": """
#[derive(Debug)]
pub struct Packet(
    #[cfg(not(feature = "erased"))] pub u32,
    #[cfg(feature = "erased")] pub Box<dyn fmt::Debug>,
);
pub fn run(value: Packet) -> String { format!("{value:?}") }
""",
}


def _fixture(tmp_path: Path, core: Path, monkeypatch: pytest.MonkeyPatch, extra: str) -> Path:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        core,
        files={
            "crates/app/Cargo.toml": APP + "\n[features]\nerased = []\n",
            "crates/app/src/lib.rs": "pub mod caller;\npub mod bridge;\npub mod item_fmt;\n",
            "crates/app/src/caller.rs": PREFIX + FORMATTING + extra,
            "crates/app/src/bridge.rs": """pub const TOKEN: u32 = 7;
pub fn other() -> u32 { crate::item_fmt::marker() }
pub fn item() -> crate::item_fmt::Item { crate::item_fmt::Item }
""",
            "crates/app/src/item_fmt.rs": """pub struct Item;
impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("item") }
}
pub fn marker() -> u32 { 8 }
""",
        },
        rules=(RULE,),
        type_reach=True,
    )
    subprocess.run(
        [
            "cargo",
            "check",
            "--locked",
            "--offline",
            "--all-features",
            "--jobs",
            "2",
            "--target-dir",
            str(tmp_path / "oracle-target"),
        ],
        cwd=root / "crates",
        check=True,
        capture_output=True,
    )
    return root


def _field_types(cache: Path) -> dict[str, set[tuple[str, str | None]]]:
    by_config: dict[str, set[tuple[str, str | None]]] = {}
    for path in cache.glob("work/*/*/raw/app-*.jsonl"):
        build, table, *records = (json.loads(line) for line in path.read_text().splitlines())
        if build["test"] or build["crate_types"] != ["lib"]:
            continue
        names = table["v"]
        fields = set()
        for row in records:
            if row["k"] != "fmt_field":
                continue
            assert names[row["unit"]] == build["unit"]
            assert names[row["file"]] == "crates/app/src/caller.rs"
            assert names[row["owner"]] and names[row["slot"]]
            assert row["line"] > 0 and row["col"] >= 0
            stop = row["stop"]
            fields.add((names[row["ty"]], names[stop] if stop is not None else None))
        by_config[build["cfg"]] = fields
    return by_config


@pytest.mark.parametrize("case", CONTROLS)
def test_an_open_formatter_keeps_the_pair(tmp_path, release_core, monkeypatch, case):
    root = _fixture(tmp_path, release_core, monkeypatch, CONTROLS[case])
    frame = validate(root)["frame"]
    assert runtime_status(frame, RULE["id"]) == "UNKNOWN", frame["explained"]
    assert_open_pair(frame, RULE["id"], SOURCE, TARGET)
    [hold] = [
        gap["rust_dispatch"]
        for gap in frame["collection_gaps"]
        if gap.get("rust_dispatch", {}).get("source") == SOURCE
        and gap["rust_dispatch"]["target"] == TARGET
    ]
    assert hold["cause"] == "Reached"
    assert "Debug" in hold["detail"]
    assert "crates/app/src/caller.rs:" in hold["detail"]
    assert any(
        row["diagnosis"] == "runtime_selection" and TARGET in row["cause"]
        for row in frame["windows"]["WINDOWS-ACCEPTED"]
    )
    if case == "feature-field":
        assert "all-features" in hold["detail"]
        fields = _field_types(tmp_path / "facts")
        assert all(stop is None for _, stop in fields["default"])
        assert any("dyn" in ty and stop == "erased" for ty, stop in fields["all-features"])


@pytest.mark.parametrize("extra", ["", LITERAL], ids=["derived", "literal-custom"])
def test_a_concrete_formatter_removes_the_pair(tmp_path, release_core, monkeypatch, extra):
    root = _fixture(tmp_path, release_core, monkeypatch, extra)
    assert runtime_status(validate(root, allow_build=False)["frame"], RULE["id"]) == "UNKNOWN"
    frame = validate(root)["frame"]
    assert runtime_status(frame, RULE["id"]) == "PASS", frame["explained"]
    assert not any(
        gap.get("rust_dispatch", {}).get("source") == SOURCE
        and gap["rust_dispatch"]["target"] == TARGET
        for gap in frame["collection_gaps"]
    )


def test_static_formatting_keeps_the_selected_implementation(tmp_path, release_core, monkeypatch):
    source = 'pub fn use_item() -> String { format!("{:?}", crate::bridge::item()) }'
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, source))["frame"]
    assert runtime_status(frame, RULE["id"]) == "UNKNOWN", frame["explained"]
    assert_open_pair(frame, RULE["id"], SOURCE, TARGET)


def test_repeated_formatter_subtrees_finish_and_keep_receivers(tmp_path, release_core, monkeypatch):
    warm = _fixture(tmp_path / "warm", release_core, monkeypatch, "")
    assert runtime_status(validate(warm)["frame"], RULE["id"]) == "PASS"

    source = "#[derive(Debug)] pub struct L0;\n"
    for level in range(1, 9):
        fields = ", ".join([f"L{level - 1}"] * 8)
        source += f"#[derive(Debug)] pub struct L{level}({fields});\n"
    root = _fixture(tmp_path, release_core, monkeypatch, source)
    cache = tmp_path / "warm" / "facts"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    run = subprocess.run(
        [sys.executable, "-m", "archkeel.cli", "validate", "--root", str(root), "--json"],
        check=False,
        capture_output=True,
        timeout=20,
    )
    assert run.returncode in (0, 2), run.stderr
    assert runtime_status(json.loads(run.stdout)["frame"], RULE["id"]) == "PASS"
    expected = {f"app::caller::L{level}" for level in range(9)}
    proofs = []
    for path in cache.glob("work/*/default/raw/app-*.jsonl"):
        build, table, *records = (json.loads(line) for line in path.read_text().splitlines())
        if not build["test"]:
            names = table["v"]
            proofs.extend(
                {names[i] for i in row["receivers"]}
                for row in records
                if row["k"] == "fmt_origin"
                and row["stop"] is None
                and names[row["ty"]].split("::")[-1] == "L8"
            )
    assert proofs and all(receivers == expected for receivers in proofs)


def test_formatter_work_budget_keeps_the_pair_open(tmp_path, release_core, monkeypatch):
    source = "#[derive(Debug)] pub struct Leaf;\n"
    fields = ", ".join(["Leaf"] * 16)
    for index in range(65):
        source += f"#[derive(Debug)] pub struct Branch{index}({fields});\n"
    branches = ", ".join(f"Branch{index}" for index in range(65))
    source += f"#[derive(Debug)] pub struct Wide({branches});\n"
    source += "#[derive(Debug)] pub struct Packet(Wide);\n"
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, source))["frame"]
    assert runtime_status(frame, RULE["id"]) == "UNKNOWN", frame["explained"]
    assert_open_pair(frame, RULE["id"], SOURCE, TARGET)
    fields = _field_types(tmp_path / "facts")
    assert fields and all(
        any(ty.removeprefix("&") == "caller::Wide" and stop == "limit" for ty, stop in typed)
        for typed in fields.values()
    )
