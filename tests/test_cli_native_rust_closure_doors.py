# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A call through a callable value: static `Fn*` is a door, a run-time choice is a window (AD-2260).

The guard "no MIR window, the gap stays" is a Rust unit test of `drop_windowed` in `native/collect`.
"""

from pathlib import Path

import pytest
from rust_repository import APP, CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_generic_doors import _generic
from test_cli_native_rust_selected_eq_edge import _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark

FN_POINTER = "pub fn f(p: fn() -> u32) -> u32 {\n    p()\n}\n"
DYN_FN = "pub fn f(p: &dyn Fn() -> u32) -> u32 {\n    p()\n}\n"
STATIC = [
    "pub struct W(pub u32);\nimpl W {\n    pub fn make() -> Self {\n        Self(1)\n    }\n}\n",
    "pub trait Src {\n    type Error;\n}\npub fn f<D: Src>(_d: D) -> u32 {\n"
    "    let _e: Option<D::Error> = None;\n    1\n}\n",
    "pub fn f(x: &(String, String)) -> (String, String) {\n    x.clone()\n}\n",
]
# AD-3631 keeps the unknown target and records the caller's runtime choice separately.
HELD = [
    "pub fn f<F: Fn() -> u32>(p: F) -> u32 {\n    p()\n}\n",
    "pub fn f(p: impl Fn() -> u32) -> u32 {\n    p()\n}\n",
    "pub fn f(p: &mut impl FnMut() -> u32) -> u32 {\n    p()\n}\n",
]
# An erased receiver handed to `downcast_ref` is a window (AD-2616: an erased handover is a window,
# also when the code names its receiver). `Any::type_id` cannot be overridden, so this is a
# conservative window and no soundness gap.
ERASED = (
    "pub fn f(p: &(dyn std::any::Any + Send)) -> bool {\n    p.downcast_ref::<u32>().is_some()\n}\n"
)


@pytest.mark.parametrize("source", [FN_POINTER, DYN_FN])
def test_a_release_window_keeps_the_check_profile_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    """The compiler analysis receipt proves the window.

    The check profile has no matching window receipt.
    """
    frame = _generic(tmp_path, release_core, monkeypatch, source, [])
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["explained"]
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["id"] in frame["rule_windows"]["REQUIRES"]["ids"]
    check_gaps = {
        (frame["locations"][site]["path"], frame["locations"][site]["line"])
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row["rule"] == "REQUIRES" and row.get("written_cause") == "closure_call"
        for site in row["evidence"]
    }
    assert check_gaps == {(window["file"], window["line"])}


@pytest.mark.parametrize("source", HELD)
def test_the_invocation_of_a_generic_callable_holds_the_rules_that_read_its_module(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    frame = _generic(tmp_path, release_core, monkeypatch, source, [])
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert frame["rust_indirect_calls"]["windows"] == []
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["window_kind"] == "rust_dispatch"
    assert window["origin"] == {"kind": "gap", "id": window["id"]}
    assert frame["rule_windows"]["REQUIRES"]["ids"] == [window["id"]]
    [site] = window["evidence"]
    assert frame["locations"][site]["path"] == "crates/app/src/a/mod.rs"
    assert frame["locations"][site]["line"] == 2
    held = {
        (frame["locations"][site]["path"], frame["locations"][site]["line"], row["written_cause"])
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row["rule"] == "REQUIRES" and row.get("written_cause")
        for site in row["evidence"]
    }
    assert held == {("crates/app/src/a/mod.rs", 2, "generic_or_virtual")}, held
    # The rules that no gap reaches keep their verdict.
    assert frame["rules"]["FIXED-RUNTIME-LOAD"][1] == "PASS"


def test_an_erased_receiver_handed_to_downcast_ref_is_a_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    frame = _generic(tmp_path, release_core, monkeypatch, ERASED, [])
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    [window] = frame["rust_indirect_calls"]["windows"]
    assert window["kinds"] == ["callback_handover"], window


@pytest.mark.parametrize("source", STATIC)
def test_a_statically_bound_callable_leaves_no_gap_and_no_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    frame = _generic(tmp_path, release_core, monkeypatch, source, [])
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
    assert frame["rust_indirect_calls"]["windows"] == []


def test_a_window_in_one_feature_configuration_keeps_another_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[4]["public"] = ["native.app.d:Wrapper", "native.app.d:Tr"]
    source = (
        '#[cfg(feature = "slot")] const CALL: bool = true;\n'
        '#[cfg(not(feature = "slot"))] const CALL: bool = false;\n'
        "pub fn f(p: fn() -> u32) -> u32 {\n"
        "    if CALL { p() } else { 0 }\n"
        "}\n"
    )
    root = repository(
        tmp_path / "feature",
        release_core,
        {
            "crates/app/Cargo.toml": APP + "\n[features]\nslot = []\n",
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": "pub struct Wrapper;\npub trait Tr {}\n",
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert any(
        row["file"] == "crates/app/src/a/mod.rs" and row["line"] == 4
        for row in frame["windows"]["WINDOWS-ACCEPTED"]
    )
    audit = [row for page in frame["explain"]["audit"]["pages"] for row in page]
    assert any(row.get("written_cause") == "closure_call" for row in audit), audit
