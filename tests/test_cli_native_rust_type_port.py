# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2080: a compiler-selected operation needs proof of its written type port."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, validate
from test_cli_native_rust_selected_eq_edge import (
    FACADE_SOURCES,
    NO_A_TO_D,
    B,
    _cargo_run,
    _facade_parts,
)
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("comparison", "expected"),
    [
        ("Alias == Alias", "PASS"),
        ("crate::d::Y == crate::d::Y", "FAIL"),
        ("crate::d::Y == Alias", "FAIL"),
        ("crate::b::make() == crate::b::make()", "UNKNOWN"),
        ('read(Alias) == ""', "PASS"),
        ("copy(Alias)", "PASS"),
        ("Wrapped(Alias) == Wrapped(Alias)", "UNKNOWN"),
    ],
)
def test_a_type_port_needs_the_operation_to_use_the_written_route(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    comparison: str,
    expected: str,
) -> None:
    files = {
        **FACADE_SOURCES,
        "crates/app/src/d.rs": B + "\nimpl Y { pub fn as_str(&self) -> &'static str { "
        'HITS.fetch_add(1, Ordering::SeqCst); "" } }\n',
        "crates/app/src/a.rs": (
            f"use crate::b::Y as Alias;\npub fn same() -> bool {{ {comparison} }}\n"
        ),
    }
    if "make()" in comparison:
        files["crates/app/src/a.rs"] = f"pub fn same() -> bool {{ {comparison} }}\n"
        files["crates/app/src/b.rs"] = (
            "pub use crate::d::hits;\npub fn make() -> crate::d::Y { crate::d::Y }\n"
        )
    if comparison.startswith("read("):
        files["crates/app/src/a.rs"] += (
            "#[derive(Default)]\nstruct Extra;\n"
            "fn read(value: Alias) -> &'static str { value.as_str() }\n"
        )
    if comparison.startswith("copy("):
        files["crates/app/src/a.rs"] += "fn copy(value: Alias) -> bool { value.clone(); true }\n"
        files["crates/app/src/d.rs"] += (
            "impl Clone for Y { fn clone(&self) -> Self { "
            "HITS.fetch_add(1, Ordering::SeqCst); Y } }\n"
        )
    if comparison.startswith("Wrapped("):
        files["crates/app/src/a.rs"] += "#[derive(PartialEq)]\nstruct Wrapped(Alias);\n"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = (
        ["native.app.b:make"] if "make()" in comparison else ["native.app.b:Y"]
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=parts,
        rules=CRATE_RULES[1:],
        type_reach=True,
    )
    assert _cargo_run(root) == "1"
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if expected == "PASS":
        assert frame["rule_windows"]["REQUIRES"]["ids"]


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("let holder = crate::b::holder(); Alias == holder.value", "UNKNOWN"),
        ("Alias == crate::b::holder().value", "UNKNOWN"),
        ("let holder = crate::b::holder(); holder.value == Alias", "UNKNOWN"),
        ("let value: Alias = Alias; Alias == value", "PASS"),
        ("let holder: crate::b::Holder = crate::b::holder(); Alias == holder.value", "UNKNOWN"),
        ("let value = crate::b::make(); let compare = || Alias == value; compare()", "UNKNOWN"),
        ("Alias.matches(crate::b::make())", "UNKNOWN"),
    ],
    ids=[
        "local-field",
        "temporary-field",
        "left-field",
        "written-local",
        "written-holder-and-field",
        "inferred-capture",
        "method-argument",
    ],
)
def test_each_operand_needs_its_own_type_route(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    body: str,
    expected: str,
) -> None:
    files = {
        **FACADE_SOURCES,
        "crates/app/src/a.rs": f"use crate::b::Y as Alias;\npub fn same() -> bool {{ {body} }}\n",
        "crates/app/src/b.rs": FACADE_SOURCES["crates/app/src/b.rs"]
        + "\npub struct Holder { pub value: Y }\n"
        "pub fn holder() -> Holder { Holder { value: Y } }\n",
        "crates/app/src/d.rs": B + "\nimpl Y { pub fn matches(&self, _other: Y) -> bool { "
        "HITS.fetch_add(1, Ordering::SeqCst); true } }\n",
    }
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = [
        "native.app.b:Holder",
        "native.app.b:Y",
        "native.app.b:holder",
        "native.app.b:make",
    ]
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=parts,
        rules=(*CRATE_RULES[1:], NO_A_TO_D),
        type_reach=True,
    )
    assert _cargo_run(root) == "1"
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    assert frame["rules"]["NO-A-TO-D"][1] == "FAIL"
    if expected == "PASS":
        assert frame["rule_windows"]["REQUIRES"]["ids"]


def test_a_type_port_does_not_cover_an_impl_owned_by_another_component(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    type_source, rest = B.split("impl PartialEq", 1)
    impl_body, hits = rest.split("pub fn hits", 1)
    files = {
        **FACADE_SOURCES,
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\nmod e;\n",
        "crates/app/src/a.rs": "use crate::b::Y as Alias;\n"
        "pub fn same() -> bool { Alias == Alias }\n",
        "crates/app/src/d.rs": type_source.replace("static HITS", "pub(crate) static HITS")
        + "pub fn hits"
        + hits,
        "crates/app/src/e.rs": "use crate::d::{HITS, Y};\n"
        "use std::sync::atomic::Ordering;\nimpl PartialEq" + impl_body,
    }
    parts = list(_facade_parts(("b",)))
    parts[1]["requires"].append({"component": "e", "rationale": "The root declares the module."})
    parts[2]["requires"][0]["through"] = ["native.app.b:Y"]
    parts.append(
        {**component("e", "app", ("d",)), "packages": [], "exact_modules": ["native.app.e"]}
    )
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=tuple(parts),
        rules=CRATE_RULES[1:],
        type_reach=True,
    )
    assert _cargo_run(root) == "1"
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    assert {row["target"] for row in frame["details"]["REQUIRES"]} == {"native.app.e"}
