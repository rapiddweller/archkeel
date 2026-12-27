# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2594, AD-2260: a Debug formatter that the scan cannot bound is a window, never a silent PASS.

The reach projection of AD-1970 is retired (AD-2594): the driver emits no formatter tree
(`fmt_origin`, `fmt_field`), and a pair gap `rust_dispatch` no longer exists. The guarantee stays,
in the model of doors and windows: formatting a value through an erased `dyn Debug` hands the
value to code that the scan cannot bound, so the site is a window and the row `WINDOWS-ACCEPTED`
is FAIL. The rule that forbids a written dependency reads the doors alone: nothing in `caller`
writes `item_fmt`, so it is PASS (AD-2260 rule 2: the formatter belongs to the door of the type).
A formatter whose type is concrete has no window.
"""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from rust_repository import APP, repository, rule, statuses, validate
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


def _windows(frame: dict) -> list[tuple[str, tuple[str, ...]]]:
    return [
        (row["site"]["file"], tuple(row["kinds"]))
        for row in frame["rust_indirect_calls"]["windows"]
    ]


# The value that reaches `format!` is erased: the site hands it over, and any `Debug` can run.
ERASED = {
    "external-box": "callback_handover",
    "drop": "callback_handover",
    "dyn-reference": "callback_handover",
    "nested-erasure": "callback_handover",
    "callback": "fn_pointer",
}


@pytest.mark.parametrize("case", ERASED)
def test_an_erased_formatter_is_a_window(tmp_path, release_core, monkeypatch, case):
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, CONTROLS[case]))["frame"]
    doors = statuses({"frame": frame})
    assert doors[RULE["id"]] == "PASS", frame["explained"]
    assert doors["WINDOWS-ACCEPTED"] == "FAIL", frame["explained"]
    if case == "callback":
        [window] = [
            row
            for row in frame["windows"]["WINDOWS-ACCEPTED"]
            if row["file"] == "crates/app/src/caller.rs" and row["line"] == 9
        ]
        assert "FnPointer" in window["cause"]
    assert (
        "crates/app/src/caller.rs",
        (ERASED[case],),
    ) in _windows(frame), frame["rust_indirect_calls"]
    assert frame["status"] not in {"PASS", "CONDITIONAL_PASS"}


@pytest.mark.parametrize(
    "extra",
    [
        'pub fn show<T: fmt::Debug>(value: T) -> String { format!("{value:?}") }\n'
        "pub fn run(value: Concrete) -> (String, String) { (show(value), show(1u8)) }",
        'pub fn use_item() -> String { format!("{:?}", crate::bridge::item()) }',
    ],
    ids=["two-instances", "static-item"],
)
def test_a_static_formatter_adds_no_edge_and_no_window(tmp_path, release_core, monkeypatch, extra):
    # AD-2260 rule 2: `caller` writes no path of `item_fmt`; the type door is `bridge`.
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, extra))["frame"]
    doors = statuses({"frame": frame})
    assert doors[RULE["id"]] == "PASS", frame["explained"]
    assert doors["WINDOWS-ACCEPTED"] == "PASS", frame["explained"]
    assert _windows(frame) == []


# AD-2260 rule 2 says WHERE a derived body is judged (the type door), not that it disappears. A
# derive over `Box<dyn Debug>` runs whatever the value holds, as the manual impl does (AD-2616).
DERIVED = {
    "derive-dyn": "#[derive(Debug)]\npub struct P(pub Box<dyn fmt::Debug>);\n"
    'pub fn run(v: P) -> String { format!("{v:?}") }',
    "feature-field": CONTROLS["feature-field"],
}


@pytest.mark.parametrize("case", DERIVED)
def test_a_derived_formatter_over_an_erased_field_is_a_window(
    tmp_path, release_core, monkeypatch, case
):
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, DERIVED[case]))["frame"]
    doors = statuses({"frame": frame})
    assert doors[RULE["id"]] == "PASS", frame["explained"]
    assert doors["WINDOWS-ACCEPTED"] == "FAIL", frame["explained"]
    sites = [(file, kinds) for file, kinds in _windows(frame) if file.endswith("/caller.rs")]
    assert sites and all(kinds == ("callback_handover",) for _, kinds in sites), _windows(frame)


def test_a_derived_formatter_over_a_concrete_field_has_no_window(
    tmp_path, release_core, monkeypatch
):
    # The counter-control: the derive hands each field over as `&dyn Debug`, which erases nothing.
    source = "#[derive(Debug)]\npub struct Q(pub Concrete, pub u8);\n"
    source += 'pub fn run(v: Q) -> String { format!("{v:?}") }'
    frame = validate(_fixture(tmp_path, release_core, monkeypatch, source))["frame"]
    assert _windows(frame) == []
    assert statuses({"frame": frame})["WINDOWS-ACCEPTED"] == "PASS"


@pytest.mark.parametrize("extra", ["", LITERAL], ids=["derived", "literal-custom"])
def test_a_concrete_formatter_has_no_window(tmp_path, release_core, monkeypatch, extra):
    root = _fixture(tmp_path, release_core, monkeypatch, extra)
    # Without a build, the direct rule decides from the written code: the caller writes no path.
    written = validate(root, allow_build=False)["frame"]
    assert statuses({"frame": written})[RULE["id"]] == "PASS"
    frame = validate(root)["frame"]
    assert statuses({"frame": frame})[RULE["id"]] == "PASS", frame["explained"]
    assert _windows(frame) == []


def test_a_deep_derive_tree_finishes_and_passes(tmp_path, release_core, monkeypatch):
    # The driver follows no formatter tree any more (AD-2594): the scan must still finish in time
    # on 9 levels of derives with 8 fields each.
    warm = _fixture(tmp_path / "warm", release_core, monkeypatch, "")
    assert statuses(validate(warm))[RULE["id"]] == "PASS"

    source = "#[derive(Debug)] pub struct L0;\n"
    for level in range(1, 9):
        fields = ", ".join([f"L{level - 1}"] * 8)
        source += f"#[derive(Debug)] pub struct L{level}({fields});\n"
    root = _fixture(tmp_path, release_core, monkeypatch, source)
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "warm" / "facts"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    run = subprocess.run(
        [sys.executable, "-m", "archkeel.cli", "validate", "--root", str(root), "--json"],
        check=False,
        capture_output=True,
        timeout=20,
    )
    assert run.returncode in (0, 2), run.stderr
    assert statuses(json.loads(run.stdout))[RULE["id"]] == "PASS"
