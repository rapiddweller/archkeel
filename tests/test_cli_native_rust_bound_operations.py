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


D_ITEMS = (
    "pub trait Source { type Out; }\n"
    "pub struct Loader;\n"
    "impl Loader { pub const ALL: [u8; 2] = [1, 2]; }\n"
)
ASSOCIATED_TYPE = (
    "use crate::d::Source;\npub fn item<T>(x: T::Out) -> u32\nwhere\n    T: Source,\n{\n    1\n}\n"
)
ASSOCIATED_CONST_USE = (
    "use crate::d::Loader;\npub struct Walk {\n    pub x: [u8; Loader::ALL.len()],\n}\n"
)
ASSOCIATED_CONST = "pub struct Walk {\n    pub x: [u8; crate::d::Loader::ALL.len()],\n}\n"


def _associated(tmp_path, release_core, monkeypatch, source, port):  # noqa: ANN001, ANN202
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    if port:
        parts[2]["requires"][1]["through"] = [f"native.app.d:{port}"]
    else:
        del parts[2]["requires"][1]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[4]["public"] = ["native.app.d:Source", "native.app.d:Loader"]
    root = repository(
        tmp_path / "assoc",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": D_ITEMS,
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    return validate(root)["frame"]


@pytest.mark.parametrize(
    ("source", "port", "line"),
    [
        (ASSOCIATED_TYPE, "Source", 2),
        (ASSOCIATED_CONST, "Loader", 2),
        (ASSOCIATED_CONST_USE, "Loader", 1),
    ],
)
def test_an_associated_path_is_a_door_and_not_an_unresolved_binding(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    port: str,
    line: int,
) -> None:
    denied = _associated(tmp_path / "denied", release_core, monkeypatch, source, None)
    assert denied["rules"]["REQUIRES"][1] == "FAIL", denied["explained"]
    assert any(
        denied["locations"][key]["path"] == "crates/app/src/a.rs"
        and denied["locations"][key]["line"] == line
        for row in denied["details"]["REQUIRES"]
        for key in row["evidence"]
    )
    granted = _associated(tmp_path / "granted", release_core, monkeypatch, source, port)
    assert granted["rules"]["REQUIRES"][1] == "PASS", granted["explained"]


def test_a_super_path_is_no_unresolved_binding(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    source = (
        "pub struct Helper;\nmod inner {\n    use super::Helper;\n    pub fn f(_: Helper) {}\n}\n"
    )
    frame = _associated(tmp_path, release_core, monkeypatch, source, None)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]


def test_an_associated_type_in_a_body_keeps_a_typed_row(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A type in a body is not lowered: the site keeps its typed row and the rule stays UNKNOWN."""
    source = "pub fn f<T: Iterator>() {\n    let _: Option<T::Item> = None;\n}\n"
    frame = _associated(tmp_path, release_core, monkeypatch, source, None)
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["explained"]
    rows = [row for page in frame["explain"]["audit"]["pages"] for row in page]
    assert any(row.get("written_cause") == "unresolved_binding" for row in rows), rows


def test_a_failed_rule_still_lists_its_unresolved_written_site(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-2260 rule 12: coverage stays visible whatever the verdict of the rule."""
    source = ASSOCIATED_TYPE + "pub fn f<T: Iterator>() {\n    let _: Option<T::Item> = None;\n}\n"
    frame = _associated(tmp_path, release_core, monkeypatch, source, None)
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    rows = [row for page in frame["explain"]["audit"]["pages"] for row in page]
    assert any(row.get("written_cause") == "unresolved_binding" for row in rows), rows


@pytest.mark.parametrize(
    ("file", "source", "line"),
    [
        ("a.rs", "use super::b::Thing;\n", 1),
        ("a.rs", "use crate::b::Thing;\n", 1),
        ("lib.rs", "pub mod a;\npub mod b;\npub mod d;\nuse self::b::Thing;\n", 4),
    ],
)
def test_a_keyword_segment_hides_no_denied_path(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    file: str,
    source: str,
    line: int,
) -> None:
    """The keyword segment is no row, but the path after it is still checked."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(()))
    parts[1]["requires"] = [r for r in parts[1]["requires"] if r["component"] != "b"]
    files = {
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
        "crates/app/src/a.rs": "pub struct Mine;\n",
        "crates/app/src/b.rs": "pub struct Thing;\n",
        "crates/app/src/d.rs": D_ITEMS,
    }
    files[f"crates/app/src/{file}"] = source
    root = repository(
        tmp_path / "keyword",
        release_core,
        files,
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    assert any(
        frame["locations"][key]["path"] == f"crates/app/src/{file}"
        and frame["locations"][key]["line"] == line
        for row in frame["details"]["REQUIRES"]
        for key in row["evidence"]
    )


WRAPPED = (
    "pub struct Wrapper<T>(pub T);\n"
    "pub trait Tr { fn go(&self) -> u32; }\n"
    "impl<T> Tr for Wrapper<T> { fn go(&self) -> u32 { 1 } }\n"
)


def _generic(tmp_path, release_core, monkeypatch, source, ports):  # noqa: ANN001, ANN202
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[2]["requires"][1]["through"] = [f"native.app.d:{port}" for port in ports]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[4]["public"] = ["native.app.d:Wrapper", "native.app.d:Tr"]
    root = repository(
        tmp_path / "generic",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": WRAPPED,
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    return validate(root)["frame"]


GENERIC_CALL = "use crate::d::{Tr, Wrapper};\npub fn f<T>(x: Wrapper<T>) -> u32 {\n    x.go()\n}\n"


def test_a_generic_trait_call_needs_the_grant_of_the_trait(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The type is granted and the trait is not: the call is still a door of the trait."""
    denied = _generic(tmp_path / "denied", release_core, monkeypatch, GENERIC_CALL, ["Wrapper"])
    assert denied["rules"]["REQUIRES"][1] == "FAIL", denied["explained"]
    assert any(
        denied["locations"][key]["path"] == "crates/app/src/a.rs"
        and denied["locations"][key]["line"] == 3
        for row in denied["details"]["REQUIRES"]
        for key in row["evidence"]
    )
    granted = _generic(
        tmp_path / "granted", release_core, monkeypatch, GENERIC_CALL, ["Wrapper", "Tr"]
    )
    assert granted["rules"]["REQUIRES"][1] == "PASS", granted["explained"]


@pytest.mark.parametrize(
    "source",
    [
        "pub fn f<I: Iterator<Item = u32>>(x: I) -> Vec<u32> { x.filter(|y| *y > 1).collect() }\n",
        "#[derive(Hash, PartialOrd, PartialEq)]\npub struct W<T>(pub T);\n",
    ],
)
def test_an_adapter_chain_and_a_derive_in_generic_code_leave_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    frame = _generic(tmp_path, release_core, monkeypatch, source, [])
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]


def test_a_dyn_call_is_one_window_and_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The written call binds to the trait; the run-time choice is the window, never a PASS."""
    source = "use crate::d::Tr;\npub fn f(x: &dyn Tr) -> u32 { x.go() }\n"
    frame = _generic(tmp_path, release_core, monkeypatch, source, ["Tr"])
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
