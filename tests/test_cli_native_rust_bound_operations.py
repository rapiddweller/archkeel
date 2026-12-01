# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler-bound operations on generic values."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("source", "expected", "line"),
    [
        ("use crate::d::Run;\npub fn run() -> u32 { crate::b::opaque().run() }\n", "FAIL", 2),
        ("pub fn run<T: crate::d::Run>(x: &T) -> u32 {\n    x.run()\n}\n", "FAIL", 2),
        (
            "use crate::d::Run;\npub fn run<T: Iterator>(x: &T::Item) -> u32\n"
            "where\n    T::Item: Run,\n{\n    x.run()\n}\n",
            "FAIL",
            6,
        ),
        ("pub fn run<F: Fn() -> u32>(f: F) -> u32 { f() }\n", "PASS", None),
        (
            "pub fn run<T: crate::d::Run>(x: &T) -> u32 {\n    <T as crate::d::Run>::run(x)\n}\n",
            "FAIL",
            2,
        ),
        ("pub fn run(x: &dyn crate::d::Run) -> u32 {\n    x.run()\n}\n", "FAIL", 2),
        (
            "pub fn run<T: crate::d::Run>(x: Vec<T>) -> u32 {\n"
            "    x.iter().map(|y| y.run()).sum()\n}\n",
            "FAIL",
            2,
        ),
    ],
)
def test_bound_operation_names_the_authored_trait(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    expected: str,
    line: int | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    root = repository(
        tmp_path / "bound",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> impl crate::d::Run { crate::d::Value }\n",
            "crates/app/src/d.rs": (
                "pub trait Run { fn run(&self) -> u32; }\n"
                "pub struct Value;\n"
                "impl Run for Value { fn run(&self) -> u32 { 1 } }\n"
            ),
        },
        components=parts,
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if line is not None:
        assert any(
            frame["locations"][key]["path"] == "crates/app/src/a.rs"
            and frame["locations"][key]["line"] == line
            for row in frame["details"]["REQUIRES"]
            for key in row["evidence"]
        )


@pytest.mark.parametrize("grant_trait", [False, True])
def test_opaque_operation_needs_the_trait_grant_and_no_hidden_impl_grant(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, grant_trait: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[1]["requires"].append({"component": "e", "rationale": "The root declares the module."})
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[2]["requires"][1]["through"] = ["native.app.d:Run"]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[3]["requires"].append({"component": "e", "rationale": "The factory makes the value."})
    parts[4]["public"] = ["native.app.d:Run"]
    if not grant_trait:
        del parts[2]["requires"][1]
    parts.append(
        {**component("e", "app", ("d",)), "packages": [], "exact_modules": ["native.app.e"]}
    )
    root = repository(
        tmp_path / "opaque-impl",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\npub mod e;\n",
            "crates/app/src/a.rs": (
                "use crate::d::Run;\npub fn run() -> u32 { crate::b::opaque().run() }\n"
            ),
            "crates/app/src/b.rs": "pub fn opaque() -> impl crate::d::Run { crate::e::Value }\n",
            "crates/app/src/d.rs": "pub trait Run { fn run(&self) -> u32; }\n",
            "crates/app/src/e.rs": (
                "pub struct Value;\nimpl crate::d::Run for Value { fn run(&self) -> u32 { 1 } }\n"
            ),
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == ("PASS" if grant_trait else "FAIL"), frame["explained"]
    if not grant_trait:
        assert any(
            row["target"] == "native.app.d"
            and any(
                frame["locations"][key]["path"] == "crates/app/src/a.rs"
                and frame["locations"][key]["line"] == 2
                for key in row["evidence"]
            )
            for row in frame["details"]["REQUIRES"]
        )


@pytest.mark.parametrize(
    "source",
    [
        "use crate::d::Run;\npub fn run<T: Run>(x: &T) -> u32 { x.run() }\n",
        "use crate::d::Run;\npub fn run(x: &dyn Run) -> u32 { x.run() }\n",
        "#[derive(Clone, PartialEq)]\npub struct Wrap<T>(pub T);\n",
    ],
)
def test_a_granted_generic_or_dyn_call_passes_without_an_unresolved_site(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[2]["requires"][1]["through"] = ["native.app.d:Run"]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[4]["public"] = ["native.app.d:Run"]
    root = repository(
        tmp_path / "granted",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": "pub trait Run { fn run(&self) -> u32; }\n",
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
    assert "unresolved Rust written sites" not in frame["explained"].get("REQUIRES", "")


DERIVE_NEXT_TO_AUTHORED = (
    "#[derive(Clone, PartialEq)]\n"
    "pub struct W<T>(pub T);\n"
    "impl<T: crate::d::Run> W<T> {\n"
    "    pub fn go(&self) -> u32 {\n"
    "        self.0.run()\n"
    "    }\n"
    "}\n"
    "impl<T: crate::d::Run> std::fmt::Display for W<T> {\n"
    "    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {\n"
    '        write!(f, "{}", self.0.run())\n'
    "    }\n"
    "}\n"
)


def test_a_derive_hides_no_authored_call_on_the_same_type(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The filter reads the compiler fact `automatically_derived`: it skips derived code only."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[3]["public"] = ["native.app.b:opaque"]
    root = repository(
        tmp_path / "derive",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": DERIVE_NEXT_TO_AUTHORED,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": "pub trait Run { fn run(&self) -> u32; }\n",
        },
        components=parts,
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    lines = {
        frame["locations"][key]["line"]
        for row in frame["details"]["REQUIRES"]
        for key in row["evidence"]
        if frame["locations"][key]["path"] == "crates/app/src/a.rs"
    }
    # (a) the inherent method and (b) the hand-written trait impl stay doors.
    # (c) the derived impl gives no row.
    assert {5, 10} <= lines, lines
    assert not lines & {1, 2}, lines
