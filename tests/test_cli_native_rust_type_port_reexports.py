# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2190: Rust type-port reexports, standard blanket impl ownership and written-site spans."""

from __future__ import annotations

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import FACADE_SOURCES, _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("at_root", "published", "target"),
    [(False, True, None), (False, False, "native.app.d:Y"), (True, True, "native.app:Y")],
)
def test_only_the_library_root_checks_the_reexport_destination(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    at_root: bool,
    published: bool,
    target: str | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[1]["public"] = []
    parts[3]["public"] = []
    parts[4]["public"] = ["native.app.d:Y"] if published else []
    reexport = "pub use crate::d::Y;\n"
    root = repository(
        tmp_path / "reexport",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n"
            + (reexport if at_root else ""),
            "crates/app/src/a.rs": "",
            "crates/app/src/b.rs": "" if at_root else reexport,
            "crates/app/src/d.rs": "pub struct Y;\n",
        },
        components=parts,
        rules=(rule("INTERFACE", "interface_boundary"),),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == ("PASS" if target is None else "FAIL")
    if target is not None:
        [row] = frame["details"]["INTERFACE"]
        assert row["target"] == target
        [site] = [frame["locations"][key] for key in row["evidence"]]
        assert (site["path"], site["line"]) == (
            ("crates/app/src/lib.rs", 4) if at_root else ("crates/app/src/b/mod.rs", 1)
        )


def test_a_reexport_by_a_node_without_provides_publishes_nothing_to_its_users(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Default-deny (AD-2260 rule 4): `b` re-exports `d::Y` but its list is empty: it publishes
    nothing.

    Without a user the re-export is no crossing: the case `False-True-None` above passes. When `a`
    uses the name through `b`, the use crosses into a node that publishes nothing: FAIL.
    """
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[1]["public"] = []
    parts[3]["public"] = []
    parts[4]["public"] = ["native.app.d:Y"]
    root = repository(
        tmp_path / "reexport-user",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": (
                "pub fn same() -> bool {\n    let _ = crate::b::Y;\n    true\n}\n"
            ),
            "crates/app/src/b.rs": "pub use crate::d::Y;\n",
            "crates/app/src/d.rs": "pub struct Y;\n",
        },
        components=parts,
        rules=(rule("INTERFACE", "interface_boundary"),),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame["rules"]
    assert any(row["target"].startswith("native.app.b") for row in frame["details"]["INTERFACE"]), (
        frame["details"]
    )


def test_a_standard_blanket_impl_does_not_use_its_substituted_type_as_owner(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = ["native.app.b:make"]
    parts[3]["public"] = ["native.app.b:make"]
    root = repository(
        tmp_path / "blanket",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/a.rs": "pub fn check() -> bool { crate::b::make().into() }\n",
            "crates/app/src/b.rs": (
                "pub struct Hidden;\n"
                "impl From<Hidden> for bool { fn from(_: Hidden) -> bool { true } }\n"
                "pub fn make() -> Hidden { Hidden }\n"
            ),
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
        },
        components=parts,
        rules=(CRATE_RULES[1], rule("INTERFACE", "interface_boundary")),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["details"]
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["details"]


@pytest.mark.parametrize(
    ("source", "expected", "line"),
    [
        ("pub fn check() { let _: Option<crate::b::Map<(), ()>> = None; }", "FAIL", 1),
        ("use crate::b::*;\npub fn check() { let _ = Y; }", "FAIL", 1),
        (
            "use crate::b::*;\ntype Map = ();\npub fn check() { let _: Map = (); let _ = Y; }",
            "PASS",
            None,
        ),
        (
            "use crate::b as facade;\n"
            "pub fn check() { let _: Option<facade::Map<(), ()>> = None; }",
            "FAIL",
            2,
        ),
        (
            "use crate::b::Y as Alias;\n"
            "macro_rules! compare { ($x:expr) => { $x == Alias }; }\n"
            "pub fn check() -> bool { compare!(crate::d::Y) }",
            "FAIL",
            3,
        ),
        (
            "use crate::b::Y as Alias;\n"
            '#[cfg(feature = "check")]\n'
            "pub fn check() -> bool { Alias == Alias }",
            "PASS",
            None,
        ),
        (
            "use crate::b::Y as Alias;\n"
            '#[cfg(feature = "check")]\n'
            "pub fn check() -> bool { crate::d::Y == Alias }",
            "FAIL",
            3,
        ),
        (
            "struct Local;\n"
            "impl Local {\n"
            "    fn read() -> bool { crate::b::Y == crate::b::Y }\n"
            "    pub fn check() -> bool { Self::read() }\n"
            "}\n",
            "PASS",
            None,
        ),
        (
            "pub fn check<T: Iterator>(x: &T::Item) -> T::Item where T::Item: Clone { x.clone() }",
            "PASS",
            None,
        ),
        ("pub fn check<T: Clone>(x: &T) -> T { x.clone() }", "PASS", None),
    ],
)
def test_written_sites_keep_their_own_binding_span_and_configuration(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    expected: str,
    line: int | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = ["native.app.b:Y"]
    parts[3]["public"] = ["native.app.b:Y"]
    # `b` re-exports `Y`: its own grant to `d` needs an operation, or the re-export is a violation.
    parts[4]["public"] = ["native.app.d:Y"]
    root = repository(
        tmp_path / "written",
        release_core,
        {
            "crates/app/Cargo.toml": (
                '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n'
                "[features]\ncheck = []\n"
            ),
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": (
                "pub use crate::d::Y;\npub use std::collections::BTreeMap as Map;\n"
            ),
            "crates/app/src/d.rs": "#[derive(PartialEq)]\npub struct Y;\n",
        },
        components=parts,
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if line is not None:
        rows = frame["details"]["REQUIRES"]
        locations = {
            (frame["locations"][evidence]["path"], frame["locations"][evidence]["line"])
            for row in rows
            for evidence in row["evidence"]
        }
        assert locations == {("crates/app/src/a/mod.rs", line)}
