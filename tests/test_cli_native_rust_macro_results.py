# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3053: the result of each macro call of another crate is stated, and an unread part is a gap."""

from __future__ import annotations

from collections.abc import Collection
from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses
from rust_repository import component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


def _run(body: str) -> str:
    return f"pub fn run() {{ {body} }}\n"


# `ext` is no workspace member. The body of each macro names a third crate.
EXT = """pub use base_crate as re;
pub use either as lib;
#[macro_export] macro_rules! own_member { () => { $crate::re::make() }; }
#[macro_export] macro_rules! bare_member { () => { base_crate::make() }; }
#[macro_export] macro_rules! own_lib { () => { $crate::lib::Either::<u8, u8>::Left(1) }; }
#[macro_export] macro_rules! bare_lib { () => { either::Either::<u8, u8>::Left(1) }; }
#[macro_export] macro_rules! quiet { () => { () }; }
#[macro_export] macro_rules! same { ($l:expr, $r:expr) => { $l == $r }; }
#[macro_export] macro_rules! nothing { () => {}; }
#[macro_export] macro_rules! both {
    ($a:expr, $b:expr, $c:expr, $d:expr) => { ($a == $b, $c == $d) };
}
#[macro_export] macro_rules! each { ($x:expr) => { for _ in $x {} }; }
#[macro_export] macro_rules! hold { ($l:expr, $r:expr) => {{ let held = $l; held == $r }}; }
#[macro_export] macro_rules! measure { ($x:expr) => { $x.len() }; }
"""
MEMBER = """pub struct Item;
impl PartialEq for Item { fn eq(&self, _: &Item) -> bool { true } }
pub fn make() -> Item { Item }
pub struct Guard;
impl Drop for Guard { fn drop(&mut self) {} }
impl PartialEq for Guard { fn eq(&self, _: &Guard) -> bool { true } }
pub struct Wrap;
impl std::ops::Deref for Wrap { type Target = str; fn deref(&self) -> &str { "" } }
pub struct List;
impl IntoIterator for List {
    type Item = u8;
    type IntoIter = std::vec::IntoIter<u8>;
    fn into_iter(self) -> Self::IntoIter { Vec::new().into_iter() }
}
"""
FACTORY = """pub fn one() -> base_crate::Item { base_crate::make() }
pub fn guard() -> base_crate::Guard { base_crate::Guard }
pub fn wrap() -> base_crate::Wrap { base_crate::Wrap }
pub fn list() -> base_crate::List { base_crate::List }
"""
OWN = """pub struct Own;
impl PartialEq for Own { fn eq(&self, _: &Own) -> bool { true } }
"""
THIRD = {
    **{
        name: _run(f"let _ = ext::{name}!();")
        for name in ("own_member", "bare_member", "own_lib", "bare_lib", "quiet")
    },
    # The caller gives its expressions to an operator of the member.
    "same": _run("let _ = ext::same!(crate::factory::one(), crate::factory::one());"),
    "each": _run("ext::each!(crate::factory::list());"),
    # Each target is in the module of the call. One target elsewhere is a site.
    "own": OWN + _run("let _ = ext::both!(Own, Own, Own, Own);"),
    "mixed": OWN
    + _run("let _ = ext::both!(Own, Own, crate::factory::one(), crate::factory::one());"),
    "primitive": _run("let _ = ext::same!(1u8, 1u8);"),
    # The drop of `held` and the deref to `str` have no expression: the walk does not bind them.
    "hold": _run("let _ = ext::hold!(crate::factory::guard(), crate::factory::guard());"),
    "measure": _run("let _ = ext::measure!(crate::factory::wrap());"),
    # The expansion holds no code, so the walk has no result for the call.
    "nothing": "ext::nothing!();\n" + _run(""),
}


def _outside(root: Path, core: Path, names: Collection[str]) -> Path:
    """An app with one module for each named case, and the outside crate `ext`."""
    package = '[package]\nname = "{}"\nversion = "0.0.0"\nedition = "2021"\n{}[dependencies]\n'
    third = 'base-crate = {{ path = "{}" }}\neither = "=1.19.0"\n'
    return repository(
        root,
        core,
        {
            "vendor/ext/Cargo.toml": package.format("ext", "[workspace]\n")
            + third.format("../../crates/base"),
            "vendor/ext/src/lib.rs": EXT,
            "crates/app/Cargo.toml": package.format("app", "")
            + third.format("../base")
            + 'ext = { path = "../../vendor/ext" }\n',
            "crates/base/src/lib.rs": MEMBER,
            "crates/app/src/lib.rs": "pub mod factory;\n"
            + "".join(f"pub mod {name};\n" for name in names),
            "crates/app/src/factory.rs": FACTORY,
            **{f"crates/app/src/{name}.rs": THIRD[name] for name in names},
        },
        rules=(
            *(
                rule(
                    f"NO-{name.upper().replace('_', '-')}",
                    "forbidden_dependency",
                    source=f"native.app.{name}",
                    target="native.base_crate",
                    include_type_checking=True,
                )
                for name in names
            ),
            *(
                rule(
                    f"{name.upper()}-SCOPE",
                    "external_dependency_scope",
                    dependency=name,
                    allowed_sources=["native.base_crate"],
                )
                for name in ("ext", "either")
            ),
        ),
    )


def test_a_macro_of_another_crate_that_names_a_third_crate(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-2550: a third crate that `$crate` reaches is no path of the caller. The caller uses `ext`.

    A plain path in the body binds in the crate of the caller, so it is a use by the caller.
    A member of the workspace is a door for both forms.
    """
    use_worker_facts_cache(tmp_path, monkeypatch)
    result = validate(_outside(tmp_path / "repo", release_core, THIRD))
    failed = {name for name, status in runtime_statuses(result).items() if status == "FAIL"}
    assert failed == {
        "EXT-SCOPE",
        "EITHER-SCOPE",
        *(f"NO-{name}" for name in ("OWN-MEMBER", "BARE-MEMBER", "SAME", "EACH", "MIXED", "HOLD")),
    }
    sources = {
        name: {row["source"] for row in result["frame"]["details"].get(f"{name}-SCOPE", ())}
        for name in ("EXT", "EITHER")
    }
    assert sources == {
        # The compiler locates only the first `ext::` of a crate. The other calls keep an open row.
        "EXT": {"native.app.own_member"},
        "EITHER": {"native.app.bare_lib"},
    }


@pytest.mark.parametrize(
    ("name", "unread"),
    [
        ("hold", True),
        ("measure", True),
        ("nothing", True),
        ("quiet", False),
        ("primitive", False),
        ("own", False),
        ("mixed", False),
    ],
)
def test_a_node_that_the_walk_did_not_read_is_a_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str, unread: bool
) -> None:
    """The gap stays next to a site: `hold!` has both. One workspace holds one call, because the
    compiler locates only the first `ext::` of a crate."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    result = validate(_outside(tmp_path / "repo", release_core, [name]))
    assert runtime_statuses(result)["EXT-SCOPE"] == "FAIL"
    reasons = [gap["reason"] for gap in result["frame"]["collection_gaps"]]
    assert any("! is no macro_rules! of the workspace" in reason for reason in reasons) == unread


HAND = "let _ = crate::c::one() == crate::c::one();"
MACRO = "assert_eq!(crate::c::one(), crate::c::one());"
CONDITIONS = {
    "never": "any()",
    "windows": "windows",
    "test": "test",
    "feature": 'feature = "extra"',
}


def test_a_removed_macro_call_has_the_result_of_the_removed_code(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-2406: the `cfg` decides. A configuration that builds the call states its finding."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    modules = {
        f"{name}_{form}": _run(f"#[cfg({condition})] {body}")
        for name, condition in CONDITIONS.items()
        for form, body in (("hand", HAND), ("macro", MACRO))
    }
    rules = {
        name: rule(
            f"NO-{name.upper().replace('_', '-')}",
            "forbidden_dependency",
            source=f"native.app.{name}",
            target="native.app.b",
            include_type_checking=True,
        )
        for name in modules
    }
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/Cargo.toml": '[package]\nname = "app"\nversion = "0.0.0"\n'
            'edition = "2021"\n'
            '[features]\nextra = []\n[dependencies]\nbase-crate = { path = "../base" }\n',
            "crates/app/src/lib.rs": "".join(f"pub mod {name};\n" for name in ("b", "c", *modules)),
            "crates/app/src/b.rs": "#[derive(Debug)]\npub struct Item;\n"
            "impl PartialEq for Item { fn eq(&self, _: &Item) -> bool { true } }\n",
            "crates/app/src/c.rs": "pub fn one() -> crate::b::Item { crate::b::Item }\n",
            **{f"crates/app/src/{name}.rs": source for name, source in modules.items()},
        },
        components=(component("base", "base_crate"), component("app", "app", ("base",))),
        rules=tuple(rules.values()),
    )
    found = runtime_statuses(validate(root))
    results = {
        form: {name: found[rules[f"{name}_{form}"]["id"]] for name in CONDITIONS}
        for form in ("hand", "macro")
    }
    assert results["macro"] == results["hand"]
    assert results["macro"]["feature"] == "FAIL"
    assert results["macro"]["never"] == "PASS"


ATTRIBUTE = """#[derive(schemars::JsonSchema)]
{}pub struct Form {{ pub field: u8 }}
"""
ATTRIBUTES = {
    "clean": "",
    "path": '#[schemars(extend("x" = serde_json::Value::Null))]\n',
    "macro": '#[schemars(extend("x" = serde_json::json!(1)))]\n',
}


@pytest.mark.parametrize("case", ATTRIBUTES)
def test_a_macro_in_the_argument_of_an_attribute_is_never_silent(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, case: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    package = '[package]\nname = "{}"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\n'
    scope: dict[str, Any] = rule(
        "JSON-SCOPE",
        "external_dependency_scope",
        dependency="serde_json",
        allowed_sources=["native.base_crate"],
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/base/Cargo.toml": package.format("base-crate") + 'serde_json = "1"\n',
            "crates/base/src/lib.rs": "use serde_json::Value;\n"
            "pub fn one() -> Value { Value::Null }\n",
            "crates/app/Cargo.toml": package.format("app")
            + 'base-crate = { path = "../base" }\nserde_json = "1"\nschemars = "=1.2.3"\n',
            "crates/app/src/lib.rs": ATTRIBUTE.format(ATTRIBUTES[case]),
        },
        rules=(scope,),
    )
    result = validate(root)
    found = runtime_statuses(result)["JSON-SCOPE"]
    expected = {"PASS"} if case == "clean" else {"FAIL", "UNKNOWN"}
    assert found in expected, result["frame"]["collection_gaps"]


def test_a_macro_call_in_a_file_outside_the_scan_is_an_unresolved_row(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """#3059, D11: no file of the scan can hold the result, so the module holds it."""
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    build = (
        'fn main() {\n    let out = std::env::var("OUT_DIR").unwrap();\n'
        '    std::fs::write(out + "/part.rs", "pub fn run() { assert!(true); }").unwrap();\n}\n'
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/build.rs": build,
            "crates/app/src/lib.rs": 'include!(concat!(env!("OUT_DIR"), "/part.rs"));\n',
        },
    )
    validate(root)
    receipts = [
        path.read_text()
        for path in (tmp_path / "cache").rglob("raw/app-*.jsonl")
        if '"crate":"app"' in path.read_text()
    ]
    assert receipts
    assert all('"k":"door_unlocated"' in text for text in receipts)
