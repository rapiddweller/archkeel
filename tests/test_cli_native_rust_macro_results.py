# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3053: the result of each macro call of another crate is stated, and an unread part is a gap."""

from __future__ import annotations

import json
from collections.abc import Collection, Mapping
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
        "EXT": {f"native.app.{name}" for name in THIRD},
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
    """The gap stays next to a site: `hold!` has both."""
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


NESTED = {
    "m": "macro_rules! outer { () => { crate::b::inner!() }; }\npub(crate) use outer;\n",
    "b": "macro_rules! inner { () => { 1 }; }\npub(crate) use inner;\n",
    "one": _run("let _ = crate::m::outer!();"),
    "two": _run("let _ = crate::m::outer!();"),
    # The body of `json!` calls a macro of its crate at one place for each call.
    "json_one": _run('let _ = serde_json::json!({"a": 1});'),
    "json_two": _run('let _ = serde_json::json!({"a": 1});'),
}


@pytest.mark.parametrize("governed", [("one", "two"), ("two",)], ids=["both", "second_only"])
def test_each_caller_of_a_nested_macro_has_its_own_use(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    governed: tuple[str, ...],
) -> None:
    """The order of a compiler span ignores the expansion. The second caller was dropped (#3053)."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    manifest = (
        '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n'
        '[dependencies]\nserde_json = "=1.0.157"\n'
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/Cargo.toml": manifest,
            "crates/app/src/lib.rs": "".join(f"pub mod {name};\n" for name in NESTED),
            **{f"crates/app/src/{name}.rs": text for name, text in NESTED.items()},
        },
        rules=(
            *(
                rule(
                    f"NO-{name.upper()}",
                    "forbidden_dependency",
                    source=f"native.app.{name}",
                    target="native.app.b",
                    include_type_checking=True,
                )
                for name in governed
            ),
            rule(
                "JSON",
                "external_dependency_scope",
                dependency="serde_json",
                allowed_sources=[
                    "native.base_crate" if "one" in governed else "native.app.json_one"
                ],
            ),
        ),
    )
    result = validate(root)
    found = runtime_statuses(result)
    assert {found[f"NO-{name.upper()}"] for name in governed} == {"FAIL"}
    sources = {row["source"] for row in result["frame"]["details"]["JSON"]}
    assert sources == {f"native.app.json_{name}" for name in governed}


UNREAD_GAPS = ("is no macro_rules! of the workspace", "was not read completely")


def _unread(result: dict[str, Any]) -> set[str]:
    """The files of the gaps for a macro call that nobody read."""
    return {
        result["frame"]["locations"][gap["evidence"][0]]["path"]
        for gap in result["frame"]["collection_gaps"]
        if any(text in gap["reason"] for text in UNREAD_GAPS)
    }


# One crate for each way to bind the name `ext`. The outside crates `ext` and `other` have the same
# macro. `FIRST` holds the only lookup that the compiler locates. The definition decides
# the last call.
FIRST = "pub mod first { pub fn run() { let _ = ::ext::same!(1u8, 1u8); } }\n"
CALL = "pub fn run() { let _ = ext::same!(1u8, 1u8); }\n"
BY_MACRO = "macro_rules! make {{ () => {{ {} }}; }}\nmake!();\n"
# Case -> (source, the crate that the row of the last line names). None: the row stays open.
HEADS: dict[str, tuple[str, str | None]] = {
    "plain": (FIRST + CALL, "ext"),
    "cfg_off": (FIRST + "#[cfg(any())]\nuse other as ext;\n" + CALL, "ext"),
    "renamed": (FIRST + CALL, "other"),
    # `ext` hands on a macro of `other`: the head and the definition name two crates.
    "handed_on": (FIRST + "pub fn run() { let _ = ext::moved!(1u8, 1u8); }\n", None),
    "alias": (FIRST + "use other as ext;\n" + CALL, None),
    "cfg_on": (FIRST + "#[cfg(all())]\nuse other as ext;\n" + CALL, None),
    # The module hands on the macro of `ext`: the module is a door of its own.
    "module": (FIRST + "mod ext { pub use ::ext::same; }\n" + CALL, None),
    "block_use": (
        FIRST + "pub fn run() { use other as ext; let _ = ext::same!(1u8, 1u8); }\n",
        None,
    ),
    "block_mod": (
        FIRST + "pub fn run() { mod ext { pub use other::same; } let _ = ext::same!(1u8, 1u8); }\n",
        None,
    ),
    "extern_other": ("extern crate other as ext;\n" + CALL, None),
    "extern_self": (
        "extern crate self as ext;\n"
        "#[macro_export] macro_rules! same { ($l:expr, $r:expr) => { $l == $r }; }\n"
        "pub mod user { " + CALL.strip() + " }\n",
        "extern_self",
    ),
}
# With a dependency `ext`, the compiler rejects these names as ambiguous (E0659).
WITHOUT_EXT: dict[str, tuple[str, str | None]] = {
    "glob": ("mod inner { pub use other as ext; }\nuse inner::*;\n" + CALL, None),
    "outside_glob": ("use other::scope::*;\n" + CALL, None),
    "written_use": (BY_MACRO.format("use other as ext;") + CALL, None),
    "written_mod": (BY_MACRO.format("mod ext { pub use other::same; }") + CALL, None),
}


def test_the_row_of_a_macro_path_names_the_crate_that_defines_the_macro(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The expanded definition names the owner. A name that the crate binds keeps the row open."""
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    package = '[package]\nname = "{}"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\n'
    same = "#[macro_export] macro_rules! same { ($l:expr, $r:expr) => { $l == $r }; }\n"
    other = 'other = { path = "../../vendor/other" }\n'
    needs = {
        **dict.fromkeys(HEADS, other + 'ext = { path = "../../vendor/ext" }\n'),
        **dict.fromkeys(WITHOUT_EXT, other),
        "renamed": 'ext = { path = "../../vendor/other", package = "other" }\n',
    }
    cases = {**HEADS, **WITHOUT_EXT}
    files = {
        "vendor/other/Cargo.toml": package.format("other"),
        "vendor/other/src/lib.rs": same
        + "pub mod scope { pub mod ext { pub use crate::same; } }\n",
        "vendor/ext/Cargo.toml": package.format("ext") + 'other = { path = "../other" }\n',
        "vendor/ext/src/lib.rs": same + "pub use other::same as moved;\n",
    }
    members = ", ".join(f'"{name}"' for name in ("base", "app", *cases))
    files["crates/Cargo.toml"] = f'[workspace]\nresolver = "2"\nmembers = [{members}]\n'
    for case, (source, _) in cases.items():
        files[f"crates/{case}/Cargo.toml"] = package.format(case) + needs[case]
        files[f"crates/{case}/src/lib.rs"] = source
    # Without a path there is no head to bind. The scan does not know the macro: a gap.
    files["crates/app/Cargo.toml"] = package.format("app") + other
    files["crates/app/src/lib.rs"] = (
        "#[macro_use] extern crate other;\npub fn run() { let _ = same!(1u8, 1u8); }\n"
    )
    result = validate(repository(tmp_path / "repo", release_core, files))
    assert "crates/app/src/lib.rs" in _unread(result)
    found = {}
    for case, (source, _) in cases.items():
        rows = []
        for path in (tmp_path / "cache").rglob(f"default/raw/{case}-*.jsonl"):
            records = [json.loads(line) for line in path.read_text().splitlines()]
            names = next(row["v"] for row in records if row["k"] == "str")
            rows += [
                row["site"] and names[row["site"][1]]
                for row in records
                if row["k"] == "door_site"
                and row["line"] == source.count("\n")
                # A row with the path of the macro, or an open row.
                and (row["site"] is None or row["site"][0] in (0, 1) or len(row["site"]) == 4)
            ]
        found[case] = set(rows)
    assert found == {case: {owner} for case, (_, owner) in cases.items()}


QUIET = """macro_rules! named { ($name:ident) => {
    #[doc = concat!("The type ", stringify!($name))]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct $name { pub value: Vec<String> }
    impl $name {
        pub const TEXT: &'static str = concat!("a ", stringify!($name), env!("CARGO_PKG_NAME"));
        pub fn text() -> String { format!("{} {}", stringify!($name), Self::TEXT) }
    }
}; }
named!(Row);
macro_rules! add { ($l:expr, $r:expr) => { $l.checked_add($r)? }; }
pub fn run() -> Option<usize> { Some(add!(1usize, 2usize)) }
"""


def test_a_literal_or_a_derive_in_a_macro_is_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`concat!` takes the literal of `stringify!`. A derive belongs to the door of its type."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(tmp_path / "repo", release_core, {"crates/app/src/lib.rs": QUIET})
    gaps = [gap["reason"] for gap in validate(root)["frame"]["collection_gaps"]]
    unread = ("is no macro_rules! of the workspace", "was not read completely")
    assert not [gap for gap in gaps if any(text in gap for text in unread)]


def test_a_macro_call_in_a_file_that_no_configuration_opened(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-2406: a platform row covers the written module tree below its `mod` line.

    Each `mod` line that reaches the file needs the row. Without it the call is unread. The name of
    the macro decides nothing.
    """
    use_worker_facts_cache(tmp_path, monkeypatch)
    body = _run('let _ = format!("{}", 1); let _ = matches!(1, 1);')
    source = "crates/app/src"
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            f"{source}/lib.rs": """#[cfg(not(any(unix, windows)))]
pub mod covered;
#[cfg(not(any(unix, windows)))]
mod inline { pub mod held; }
#[cfg(custom_flag)]
mod uncovered;
#[cfg(custom_flag)]
#[path = "covered/twice.rs"]
mod second;
""",
            f"{source}/covered.rs": "mod below;\nmod twice;\n" + body,
            f"{source}/covered/below.rs": "mod deep;\n" + body,
            f"{source}/covered/below/deep.rs": body,
            f"{source}/covered/twice.rs": body,
            f"{source}/inline/held.rs": body,
            f"{source}/uncovered.rs": body,
        },
    )
    result = validate(root)
    rows = [(row["file"], row["line"]) for row in result["frame"]["platform_coverage"]]
    assert rows == [(f"{source}/lib.rs", 2), (f"{source}/lib.rs", 4)]
    assert _unread(result) == {f"{source}/uncovered.rs", f"{source}/covered/twice.rs"}


# `parse` gives each token the span of the call: the nodes and the call have one position.
SAME_SPAN = """extern crate proc_macro;
use proc_macro::TokenStream;
#[proc_macro] pub fn hold(_: TokenStream) -> TokenStream {
    "{ let held = crate::factory::guard(); held == crate::factory::guard() }".parse().unwrap()
}
#[proc_macro] pub fn compare(_: TokenStream) -> TokenStream {
    "crate::factory::guard() == crate::factory::guard()".parse().unwrap()
}
#[proc_macro] pub fn module(_: TokenStream) -> TokenStream {
    "{ mod written { pub fn run() {} } written::run() }".parse().unwrap()
}
"""


@pytest.mark.parametrize(
    ("name", "unread"), [("hold", True), ("compare", False), ("module", False)]
)
def test_an_unread_node_at_the_position_of_its_call_is_a_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str, unread: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    package = '[package]\nname = "{}"\nversion = "0.0.0"\nedition = "2021"\n{}'
    library = package.format("pm", "[lib]\nproc-macro = true\n[workspace]\n")
    needs = 'base-crate = { path = "../base" }\npm = { path = "../../vendor/pm" }\n'
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "vendor/pm/Cargo.toml": library,
            "vendor/pm/src/lib.rs": SAME_SPAN,
            "crates/app/Cargo.toml": package.format("app", "[dependencies]\n" + needs),
            "crates/base/src/lib.rs": MEMBER,
            "crates/app/src/lib.rs": "pub mod factory;\npub mod case;\n",
            "crates/app/src/factory.rs": FACTORY,
            "crates/app/src/case.rs": _run(f"let _ = pm::{name}!();"),
        },
        rules=(
            rule(
                "PM",
                "external_dependency_scope",
                dependency="pm",
                allowed_sources=["native.base_crate"],
            ),
        ),
    )
    result = validate(root)
    # The call belongs to the module that writes it, not to a module that the macro writes there.
    assert {row["source"] for row in result["frame"]["details"]["PM"]} == {"native.app.case"}
    assert _unread(result) == ({"crates/app/src/case.rs"} if unread else set())


TEXT = """pub struct Text(String);
pub fn make() -> Text { Text(String::new()) }
impl std::ops::Deref for Text { type Target = String; fn deref(&self) -> &String { &self.0 } }
impl std::ops::DerefMut for Text { fn deref_mut(&mut self) -> &mut String { &mut self.0 } }
"""
# The deref from `Text` to `String` has no expression: the driver does not bind it.
UNREAD, READ = "crate::factory::text()", "String::new()"


def _write(value: str, name: str = "write") -> str:
    return f'{{ use std::fmt::Write as _; let _ = {name}!({value}, "x"); }}'


def _governed(root: Path, core: Path, names: Collection[str], files: Mapping[str, str]) -> Path:
    """An app whose named modules must not use the crate of `Text`."""
    return repository(
        root,
        core,
        {
            "crates/base/src/lib.rs": TEXT,
            "crates/app/src/lib.rs": "pub mod factory;\n"
            + "".join(f"pub mod {name};\n" for name in names),
            "crates/app/src/factory.rs": "pub fn text() -> base_crate::Text "
            "{ base_crate::make() }\n",
            **files,
        },
        rules=tuple(
            rule(
                f"NO-{name.upper()}",
                "forbidden_dependency",
                source=f"native.app.{name}",
                target="native.base_crate",
                include_type_checking=True,
            )
            for name in names
        ),
    )


COMPUTED = 'include!(concat!("../gen", "/x.in"));\n'
BY_OWN_MACRO = "macro_rules! open { () => { " + COMPUTED.strip() + " }; }\nopen!();\n"


@pytest.mark.parametrize(
    ("user", "two", "owners"),
    [
        ('include!("../gen/x.in");\n', COMPUTED, {"user"}),
        (COMPUTED, "", {"user"}),
        (COMPUTED, COMPUTED, {"user", "two"}),
        (BY_OWN_MACRO, "", set()),
    ],
    ids=["literal", "computed", "two_computed", "by_macro"],
)
def test_an_unread_call_in_an_included_file_names_no_foreign_module(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    user: str,
    two: str,
    owners: set[str],
) -> None:
    """Each module that can open the file holds the gap. Without one, the gap holds each rule."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    files = {
        "crates/app/src/user.rs": user,
        "crates/app/src/two.rs": two,
        "crates/app/gen/x.in": _run(_write(UNREAD)),
    }
    result = validate(_governed(tmp_path / "repo", release_core, ("user", "two"), files))
    # The included file is no input of the scan. The gap names it, and cites the `include!` line.
    places = result["frame"]["locations"]
    gaps = [
        (gap["subjects"], [places[one]["path"] for one in gap["evidence"]])
        for gap in result["frame"]["collection_gaps"]
        if "was not read completely: crates/app/gen/x.in:1" in gap["reason"]
    ]
    held = [([f"native.app.{name}"], [f"crates/app/src/{name}.rs"]) for name in sorted(owners)]
    assert sorted(gaps) == (held or [([], [])])
    found = runtime_statuses(result)
    including = {name for name, text in (("user", user), ("two", two)) if text}
    assert {found[f"NO-{name.upper()}"] for name in including} == {"UNKNOWN"}


@pytest.mark.parametrize("place", ["same_module", "other_module"])
@pytest.mark.parametrize(
    ("form", "value"),
    [("name", UNREAD), ("name", READ), ("argument", UNREAD)],
    ids=["unread", "read", "unread_argument"],
)
def test_a_project_macro_is_a_gap_only_if_a_part_was_not_read(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    place: str,
    form: str,
    value: str,
) -> None:
    """The macro has no site in both forms. Only the part that nobody read holds the caller."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    # With `$m!`, the body does not name the outside macro: only the call shows it.
    parameter, name, argument = ("", "write", "") if form == "name" else ("$m:ident", "$m", "write")
    macro = f"macro_rules! own {{ ({parameter}) => {{ {_write(value, name)} }}; }}\n"
    files = {
        "crates/app/src/m.rs": macro + "pub(crate) use own;\n",
        "crates/app/src/user.rs": _run(f"crate::m::own!({argument});"),
    }
    if place == "same_module":
        files = {
            "crates/app/src/m.rs": "",
            "crates/app/src/user.rs": macro + _run(f"own!({argument});"),
        }
    result = validate(_governed(tmp_path / "repo", release_core, ("m", "user"), files))
    unread = value == UNREAD
    assert ("crates/app/src/user.rs" in _unread(result)) == unread
    assert runtime_statuses(result)["NO-USER"] == ("UNKNOWN" if unread else "PASS")
    assert unread or not result["frame"]["collection_gaps"]


CONVERT_MAKE = """use std::{rc::Rc, sync::Arc};
use crate::tr::Tr;
pub fn one() -> crate::ty::T { crate::ty::T }
pub fn boxed<const N: usize>(_: [Box<dyn Tr>; N]) {}
pub fn by_ref<const N: usize>(_: [&dyn Tr; N]) {}
pub fn rc<const N: usize>(_: [Rc<dyn Tr>; N]) {}
pub fn arc<const N: usize>(_: [Arc<dyn Tr>; N]) {}
pub fn call<const N: usize>(_: [Box<dyn Fn()>; N]) {}
pub fn boxed_v(_: Vec<Box<dyn Tr>>) {}
pub fn by_ref_v(_: Vec<&dyn Tr>) {}
pub fn rc_v(_: Vec<Rc<dyn Tr>>) {}
pub fn arc_v(_: Vec<Arc<dyn Tr>>) {}
pub fn call_v(_: Vec<Box<dyn Fn()>>) {}
pub fn same(it: Box<dyn Tr>) -> Box<dyn Tr> { it }
pub fn yes() -> bool { true }
"""
CONVERT = {
    "crates/app/src/make.rs": CONVERT_MAKE,
    "crates/app/src/ty.rs": "pub struct T;\nimpl T { pub fn go(&self) {} }\n",
    "crates/app/src/tr.rs": "pub trait Tr { fn run(&self) {} }\n",
    "crates/app/src/im.rs": "impl crate::tr::Tr for crate::ty::T {}\n",
}
ELEMENTS = {
    "boxed": "Box::new(crate::make::one())",
    "by_ref": "&crate::make::one()",
    "rc": "std::rc::Rc::new(crate::make::one())",
    "arc": "std::sync::Arc::new(crate::make::one())",
    "call": "Box::new(|| { crate::make::one(); })",
}


def _convert_rules(sources: Collection[str]) -> tuple[dict[str, Any], ...]:
    return tuple(
        rule(
            f"{source}-{target}".upper().replace("_", "-"),
            "forbidden_dependency",
            source=f"native.app.{source}",
            target=f"native.app.{target}",
            include_type_checking=True,
        )
        for source in sources
        for target in ("ty", "tr", "im")
    )


def test_a_converted_element_has_the_result_of_the_hand_written_array(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The value becomes a trait object as an element. Its type, trait and impl are not named."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    calls = {
        "hand": {name: f"crate::make::{name}([{value}]);" for name, value in ELEMENTS.items()},
        "written": {
            name: f"crate::make::{name}_v(vec![{value}]);" for name, value in ELEMENTS.items()
        },
    }
    operations = {
        "make": ["native.app.ty:T", "native.app.tr:Tr"],
        "im": ["native.app.ty:T", "native.app.tr:Tr"],
        "hand": [f"native.app.make:{name}" for name in ("one", *ELEMENTS)],
        "written": ["native.app.make:one", *(f"native.app.make:{name}_v" for name in ELEMENTS)],
    }

    def part(label: str) -> dict[str, Any]:
        granted = operations.get(label, [])
        needs = tuple(sorted({item.split(".")[2].split(":")[0] for item in granted}))
        made = component(label, "app", needs)
        for need in made["requires"]:
            owner = f"native.app.{need['component']}:"
            need["through"] = [item for item in granted if item.startswith(owner)]
        return {**made, "packages": [], "exact_modules": [f"native.app.{label}"]}

    modules = ("hand", "written", "make", "ty", "tr", "im")
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            **CONVERT,
            "crates/app/src/lib.rs": "".join(f"pub mod {name};\n" for name in modules),
            **{
                f"crates/app/src/{module}.rs": _run(" ".join(lines.values()))
                for module, lines in calls.items()
            },
        },
        components=(
            component("base", "base_crate"),
            {
                **component("root", "app", ("base", *modules)),
                "packages": [],
                "exact_modules": ["native.app", "native.app.cargo_toml"],
            },
            *map(part, modules),
        ),
        rules=(
            rule("REQUIRES", "complete_requires"),
            rule("CYCLES", "no_component_cycles", level="module"),
            *_convert_rules(("hand", "written")),
        ),
    )
    result = validate(root)
    assert set(runtime_statuses(result).values()) == {"PASS"}, runtime_statuses(result)
    assert result["frame"]["collection_gaps"] == []


def test_only_the_element_itself_needs_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A conversion in another place of the macro keeps the gap. The written type stays a site."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    made = "Box::new(crate::ty::T)"
    held = {
        "argument": f"crate::make::boxed_v(vec![crate::make::same({made})]);",
        "block": f"crate::make::boxed_v(vec![{{ {made} }}]);",
        "branch": f"crate::make::boxed_v(vec![if crate::make::yes() {{ {made} }} "
        f"else {{ {made} }}]);",
        "arms": f"crate::make::boxed_v(vec![match crate::make::yes() {{ _ => {made} }}]);",
        "repeat": "crate::make::rc_v(vec![std::rc::Rc::new(crate::ty::T); 1]);",
    }
    read = {
        "named": f"crate::make::boxed_v(vec![{made}]);",
        "calls": "crate::make::call_v(vec![Box::new(|| crate::ty::T.go())]);",
        "captures": "let t = crate::ty::T; crate::make::call_v(vec![Box::new(move || t.go())]);",
    }
    cases = {**held, **read}
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            **CONVERT,
            "crates/app/src/lib.rs": "".join(
                f"pub mod {name};\n" for name in ("make", "ty", "tr", "im", *cases)
            ),
            **{f"crates/app/src/{name}.rs": _run(body) for name, body in cases.items()},
        },
        rules=_convert_rules(cases),
    )
    result = validate(root)
    found = runtime_statuses(result)
    assert {found[f"{name.upper()}-TY"] for name in cases} == {"FAIL"}
    assert _unread(result) == {f"crates/app/src/{name}.rs" for name in held}
    windows = result["frame"]["rust_indirect_calls"]["windows"]
    files = {row["site"]["file"] for row in windows if "callback_handover" in row["kinds"]}
    assert files == {f"crates/app/src/{name}.rs" for name in ("argument", "repeat")}


def test_derived_code_at_the_position_of_a_call_is_not_part_of_the_call(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`schema_with` puts a `concat!` and other derived code at the position of its literal."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    source = """pub mod shapes;
use shapes::shape;
#[derive(schemars::JsonSchema)]
pub struct Form { #[schemars(schema_with = "shape")] pub field: u8 }
"""
    shapes = """pub fn shape(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::Schema::from(true)
}
"""
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/app/Cargo.toml": '[package]\nname = "app"\nversion = "0.0.0"\n'
            'edition = "2021"\n[dependencies]\nschemars = "=1.2.3"\n',
            "crates/app/src/lib.rs": source,
            "crates/app/src/shapes.rs": shapes,
        },
    )
    assert _unread(validate(root)) == set()
