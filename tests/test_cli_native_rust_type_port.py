# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2190: check the written entry and the selected operation separately."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, rule, validate
from rustc_dev_support import use_worker_facts_cache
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
        ("crate::b::make() == crate::b::make()", "FAIL"),
        ('read(Alias) == ""', "PASS"),
        ("copy(Alias)", "PASS"),
        ("Wrapped(Alias) == Wrapped(Alias)", "PASS"),
    ],
)
def test_a_type_port_covers_the_operation_and_only_its_written_entry(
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
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[3]["public"] = ["native.app.b:Y"]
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
    if comparison == "crate::d::Y == Alias":
        [row] = frame["details"]["REQUIRES"]
        [site] = [frame["locations"][key] for key in row["evidence"]]
        assert (site["path"], site["line"]) == ("crates/app/src/a.rs", 2)
        assert row["target"] == "native.app.d"
        assert row["cause"] == "undeclared component dependency"


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("let holder = crate::b::holder(); Alias == holder.value", "PASS"),
        ("Alias == crate::b::holder().value", "PASS"),
        ("let holder = crate::b::holder(); holder.value == Alias", "PASS"),
        ("let value: Alias = Alias; Alias == value", "PASS"),
        ("let holder: crate::b::Holder = crate::b::holder(); Alias == holder.value", "PASS"),
        ("let value = crate::b::make(); let compare = || Alias == value; compare()", "PASS"),
        ("Alias.matches(crate::b::make())", "PASS"),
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
def test_operand_history_does_not_change_the_selected_owner(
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
    parts[3]["public"] = ["native.app.b:Y"]
    parts[2]["requires"][0]["through"] = [
        "native.app.b:Holder",
        "native.app.b:Y",
        "native.app.b:holder",
        "native.app.b:make",
    ]
    use_worker_facts_cache(tmp_path, monkeypatch)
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
    parts[3]["public"] = ["native.app.b:Y"]
    parts[1]["requires"].append({"component": "e", "rationale": "The root declares the module."})
    parts[2]["requires"][0]["through"] = ["native.app.b:Y"]
    parts.append(
        {**component("e", "app", ("d",)), "packages": [], "exact_modules": ["native.app.e"]}
    )
    use_worker_facts_cache(tmp_path, monkeypatch)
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


@pytest.mark.parametrize(
    ("call", "implementation"),
    [
        ("Y.selected()", "impl crate::d::Gate for crate::d::Y {}"),
        ("<Y as Gate>::selected(&Y)", "impl crate::d::Gate for crate::d::Y {}"),
        ("Y.selected()", "impl<T> crate::d::Gate for T {}"),
    ],
)
def test_a_default_trait_method_checks_the_selected_impl_component(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    call: str,
    implementation: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[3]["public"] = ["native.app.b:Y"]
    parts[1]["requires"].append({"component": "e", "rationale": "The root declares the module."})
    for grant, port in zip(
        parts[2]["requires"], ("native.app.b:Y", "native.app.d:Gate"), strict=True
    ):
        grant["through"] = [port]
    parts.append(
        {**component("e", "app", ("d",)), "packages": [], "exact_modules": ["native.app.e"]}
    )
    root = repository(
        tmp_path / "default-method",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\nmod e;\n",
            "crates/app/src/a.rs": (
                f"use crate::{{b::Y, d::Gate}};\npub fn check() {{ {call}; }}\n"
            ),
            "crates/app/src/b.rs": "pub use crate::d::Y;\n",
            "crates/app/src/d.rs": "pub struct Y;\npub trait Gate { fn selected(&self) {} }\n",
            "crates/app/src/e.rs": f"{implementation}\n",
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    [row] = frame["details"]["REQUIRES"]
    assert row["target"] == "native.app.e"
    [site] = [frame["locations"][key] for key in row["evidence"]]
    assert (site["path"], site["line"]) == ("crates/app/src/a.rs", 2)


@pytest.mark.parametrize("published", [False, True])
def test_a_factory_grant_does_not_grant_its_return_type(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, published: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = ["native.app.b:make"]
    parts[3]["public"] = ["native.app.b:make"]
    if published:
        parts[3]["public"].append("native.app.b:Hidden")
    root = repository(
        tmp_path / "factory",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/b.rs": (
                "pub struct Hidden { pub secret: u8 }\n"
                "impl Hidden { pub fn read(&self) {} }\n"
                "pub fn make() -> Hidden { Hidden { secret: 0 } }\n"
            ),
            "crates/app/src/a.rs": (
                "pub fn check() {\n"
                "    let x = crate::b::make();\n"
                "    x.read();\n"
                "    let _ = x.secret;\n"
                "}\n"
            ),
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
        },
        components=parts,
        rules=(CRATE_RULES[1], rule("INTERFACE", "interface_boundary")),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    assert frame["rules"]["INTERFACE"][1] == ("PASS" if published else "FAIL")
    assert {(row["target"], row["cause"]) for row in frame["details"]["REQUIRES"]} == {
        ("native.app.b:Hidden", "missing dependency port")
    }
    if not published:
        assert {(row["target"], row["cause"]) for row in frame["details"]["INTERFACE"]} == {
            ("native.app.b:Hidden", "missing provider publication")
        }
    for key in ("REQUIRES",) if published else ("REQUIRES", "INTERFACE"):
        locations = {
            (frame["locations"][evidence]["path"], frame["locations"][evidence]["line"])
            for row in frame["details"][key]
            for evidence in row["evidence"]
        }
        assert locations == {("crates/app/src/a.rs", 3), ("crates/app/src/a.rs", 4)}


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
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == ("PASS" if target is None else "FAIL")
    if target is not None:
        [row] = frame["details"]["INTERFACE"]
        assert row["target"] == target
        [site] = [frame["locations"][key] for key in row["evidence"]]
        assert (site["path"], site["line"]) == (
            ("crates/app/src/lib.rs", 4) if at_root else ("crates/app/src/b.rs", 1)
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
        type_reach=True,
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
            "UNKNOWN",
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
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if expected == "UNKNOWN":
        rows = [
            row
            for page in frame["explain"]["audit"]["pages"]
            for row in page
            if row["rule"] == "REQUIRES"
        ]
        # The call `x.clone()` binds to the written bound `T::Item: Clone`. The row that stays is the
        # path `T::Item`, which the compiler does not bind to an item.
        assert not any(row.get("written_cause") == "generic_or_virtual" for row in rows), rows
        assert any(
            "native.app.a" in row["blocker"]
            and row.get("written_cause") == "unresolved_binding"
            and any(
                frame["locations"].get(evidence, {}).get("path") == "crates/app/src/a.rs"
                and frame["locations"][evidence].get("line") == 1
                for evidence in row.get("evidence", [])
            )
            for row in rows
        ), rows
    if line is not None:
        rows = frame["details"]["REQUIRES"]
        locations = {
            (frame["locations"][evidence]["path"], frame["locations"][evidence]["line"])
            for row in rows
            for evidence in row["evidence"]
        }
        assert locations == {("crates/app/src/a.rs", line)}
