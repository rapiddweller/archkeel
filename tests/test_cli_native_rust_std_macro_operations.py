# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260: an operation that a macro of another crate writes is a door of the authored call.

`write!` calls `write_fmt` on its first operand and `assert_eq!` compares its operands with `==`.
The tokens of the call show neither operation, so only the compiler can give the site (#3053). Each
case is a module that names no item of `b`. The oracle is `cargo run`: `b` counts each call.

Formatting and generic instantiation stay with the door of the type (AD-2260 rule 2). There the
macro hands the value to a function of `std`, and `std` calls the implementation.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses
from rust_repository import component, repository, rule, statuses, validate
from rust_resolved_support import _cargo_run
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev

B = """use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

static HITS: AtomicUsize = AtomicUsize::new(0);
fn hit() { HITS.fetch_add(1, Ordering::SeqCst); }
pub fn take_hits() -> usize { HITS.swap(0, Ordering::SeqCst) }

pub struct Item(u8);
impl Item { pub const fn new(value: u8) -> Self { Self(value) } }
impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool { hit(); self.0 == other.0 }
}
impl Clone for Item { fn clone(&self) -> Self { hit(); Self(self.0) } }
impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { hit(); f.write_str("item") }
}
impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { hit(); f.write_str("item") }
}

pub struct Sink;
impl Sink { pub fn write_fmt(&self, _: fmt::Arguments<'_>) { hit(); } }
pub struct Text;
impl fmt::Write for Text { fn write_str(&mut self, _: &str) -> fmt::Result { hit(); Ok(()) } }
pub trait Put { fn write_fmt(&self, _: fmt::Arguments<'_>); }
impl Put for Text { fn write_fmt(&self, _: fmt::Arguments<'_>) { hit(); } }

pub struct Inner;
pub struct Outer;
impl From<Inner> for Outer { fn from(_: Inner) -> Self { hit(); Self } }
pub struct List;
impl IntoIterator for List {
    type Item = u8;
    type IntoIter = std::vec::IntoIter<u8>;
    fn into_iter(self) -> Self::IntoIter { hit(); Vec::new().into_iter() }
}
"""
C = """use crate::b::{Inner, Item, List, Outer, Put, Sink, Text};
pub fn one() -> Item { Item::new(1) }
pub fn two() -> Item { Item::new(2) }
pub fn sink() -> Sink { Sink }
pub fn text() -> Text { Text }
pub fn put() -> Box<dyn Put> { Box::new(Text) }
pub fn fail() -> Result<(), Inner> { Err(Inner) }
pub fn done() -> Result<(), Outer> { Ok(()) }
pub fn number() -> u8 { 1 }
pub fn list() -> List { List }
"""


def _run(body: str) -> str:
    return f"pub fn run() {{ {body} }}\n"


# Case -> (source of the module, calls that `b` counts, verdict of the rule `<case> -/-> b`).
CASES = {
    # The table of the issue.
    "eq_direct": (_run("let _ = crate::c::one() == crate::c::one();"), 1, "FAIL"),
    "eq_debug_assert": (_run("debug_assert!(crate::c::one() == crate::c::one());"), 1, "FAIL"),
    "eq_assert": (_run("assert_eq!(crate::c::one(), crate::c::one());"), 1, "FAIL"),
    "write_direct": (_run('crate::c::sink().write_fmt(format_args!("x"));'), 1, "FAIL"),
    "write_macro": (_run('write!(crate::c::sink(), "x");'), 1, "FAIL"),
    "clean": (_run(""), 0, "PASS"),
    # The same operations through other macros.
    "ne_assert": (_run("assert_ne!(crate::c::one(), crate::c::two());"), 1, "FAIL"),
    "nested_std_macro": (_run("debug_assert_eq!(crate::c::one(), crate::c::one());"), 1, "FAIL"),
    "writeln_macro": (_run('writeln!(crate::c::sink(), "x");'), 1, "FAIL"),
    "write_trait": (
        "use std::fmt::Write;\n" + _run('let _ = write!(crate::c::text(), "x");'),
        1,
        "FAIL",
    ),
    "matches_guard": (
        _run("let _ = matches!(crate::c::one(), x if x == crate::c::one());"),
        1,
        "FAIL",
    ),
    "macro_in_closure": (
        _run("let f = || assert_eq!(crate::c::one(), crate::c::one()); f();"),
        1,
        "FAIL",
    ),
    "macro_in_argument": (
        _run('let _ = format!("{}", { assert_eq!(crate::c::one(), crate::c::one()); 1 });'),
        1,
        "FAIL",
    ),
    # AD-2260 rule 2: `std` runs the implementation because a value of the type exists.
    "formatting": (
        _run('let _ = format!("{} {:?}", crate::c::one(), crate::c::one());'),
        2,
        "PASS",
    ),
    "format_to_string": (
        "use std::fmt::Write;\n"
        + _run('let mut s = String::new(); let _ = write!(s, "{}", crate::c::one());'),
        1,
        "PASS",
    ),
    "vec_repeat": (_run("let _ = vec![crate::c::one(); 2];"), 1, "PASS"),
    "generic_helper": (
        "fn same<T: PartialEq + std::fmt::Debug>(l: &T, r: &T) { assert_eq!(l, r); }\n"
        + _run("same(&crate::c::one(), &crate::c::one());"),
        1,
        "PASS",
    ),
    # Macros of `std` that call no code of `b`.
    "own_type": (
        "#[derive(Debug)]\npub struct Own;\n"
        "impl PartialEq for Own { fn eq(&self, _: &Own) -> bool { true } }\n"
        + _run("assert_eq!(Own, Own);"),
        0,
        "PASS",
    ),
    "numbers": (_run('assert_eq!(crate::c::number(), 1, "{}", crate::c::number());'), 0, "PASS"),
}
# The syntax scan keeps a named gap for these macros. A call that the compiler proves is a FAIL.
# The `From` of a `?` is not bound, also in hand-written code (#3059).
UNREAD = {
    "path_call": (
        "#![allow(deprecated)]\n"
        + _run("let _ = (|| { r#try!(crate::c::fail()); crate::c::done() })();"),
        "FAIL",
    ),
    "question": (
        _run("let _ = (|| { crate::m::attempt!(crate::c::fail()); crate::c::done() })();"),
        "UNKNOWN",
    ),
    # A macro of the workspace that calls a macro of `std`, and the reverse.
    "own_macro_calls_std": (
        _run("crate::m::check_same!(crate::c::one(), crate::c::one());"),
        "FAIL",
    ),
    "std_macro_holds_own": (
        _run("assert!(crate::m::is_same!(crate::c::one(), crate::c::one()));"),
        "FAIL",
    ),
    # A `for` in the body of a macro is code of the macro.
    "for_in_macro": (_run("crate::m::each!(crate::c::list());"), "FAIL"),
    "item_macro": (
        "thread_local! { static SAME: bool = {\n"
        "    assert_eq!(crate::c::one(), crate::c::one());\n    true\n}; }\n"
        + _run("SAME.with(|_| ());"),
        "FAIL",
    ),
}
MACROS = """macro_rules! check_same { ($l:expr, $r:expr) => { assert_eq!($l, $r) }; }
macro_rules! is_same { ($l:expr, $r:expr) => { $l == $r }; }
macro_rules! attempt { ($x:expr) => { $x? }; }
macro_rules! each { ($x:expr) => { for _ in $x {} }; }
pub(crate) use {attempt, check_same, each, is_same};
"""
DYNAMIC = _run('write!(crate::c::put(), "x");')


def _rule(case: str) -> dict[str, Any]:
    return rule(
        f"NO-{case.upper().replace('_', '-')}",
        "forbidden_dependency",
        source=f"native.app.{case}",
        target="native.app.b",
        include_type_checking=True,
    )


def _workspace(root: Path, core: Path, cases: dict[str, str], macros: str = "") -> Path:
    modules = {"b": B, "c": C, "m": macros, **cases}
    calls = "".join(
        f'    app::{case}::run();\n    println!("{{}}", app::b::take_hits());\n' for case in cases
    )
    return repository(
        root,
        core,
        {
            **{f"crates/app/src/{name}.rs": text for name, text in modules.items()},
            "crates/app/src/lib.rs": "".join(f"pub mod {name};\n" for name in modules),
            "oracle/Cargo.toml": '[package]\nname = "oracle"\nversion = "0.0.0"\nedition = "2021"\n'
            '[dependencies]\napp = { path = "../crates/app" }\n[workspace]\n',
            "oracle/src/main.rs": f"fn main() {{\n{calls}}}\n",
        },
        components=(component("base", "base_crate"), component("app", "app", ("base",))),
        rules=tuple(_rule(case) for case in cases),
    )


@pytest.fixture(scope="module")
def results(
    tmp_path_factory: pytest.TempPathFactory, release_core: Path
) -> tuple[dict[str, Any], dict[str, int]]:
    directory = tmp_path_factory.mktemp("std-macro")
    root = _workspace(
        directory / "repo", release_core, {case: source for case, (source, _, _) in CASES.items()}
    )
    with pytest.MonkeyPatch.context() as patch:
        use_worker_facts_cache(directory, patch)
        result = validate(root)
    hits = dict(zip(CASES, map(int, _cargo_run(root).splitlines()), strict=True))
    return result, hits


@pytest.mark.parametrize("case", CASES)
def test_the_verdict_follows_the_code_that_the_macro_calls(
    results: tuple[dict[str, Any], dict[str, int]], case: str
) -> None:
    result, hits = results
    _, expected_hits, verdict = CASES[case]
    assert hits[case] == expected_hits
    found = runtime_statuses(result)[_rule(case)["id"]]
    assert found == verdict, result["frame"]["collection_gaps"]


def test_an_unread_macro_does_not_hide_a_proven_call(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    sources = {case: source for case, (source, _) in UNREAD.items()}
    root = _workspace(tmp_path / "repo", release_core, sources, MACROS)
    found = runtime_statuses(validate(root))
    assert _cargo_run(root).split() == ["1"] * len(UNREAD)
    assert {case: found[_rule(case)["id"]] for case in UNREAD} == {
        case: verdict for case, (_, verdict) in UNREAD.items()
    }


# Other rule kinds read the same sites. Each module of the app is a component here.
FORMS = {
    "assert_eq": (
        "    crate::c::make() == crate::c::make()\n",
        "    assert_eq!(crate::c::make(), crate::c::make());\n    true\n",
    ),
    "write": (
        '    crate::c::make().write_fmt(format_args!("x"));\n    true\n',
        '    write!(crate::c::make(), "x");\n    true\n',
    ),
}
# `assert_eq!` compares two references that it binds first. The route through a facade is not proven
# for a binding, so the written form of that case is the expansion.
EXPANDED = """    match (&crate::c::make(), &crate::c::make()) {
        (left, right) => *left == *right,
    }
"""
RULES = (
    rule("REQUIRES", "complete_requires"),
    rule("BOUNDARY", "interface_boundary"),
    rule("MODULE-CYCLE", "no_component_cycles", level="module"),
    rule("UNUSED", "unused_public", source="native.app.b"),
)


def _part(label: str, needs: tuple[str, ...], public: list[str]) -> dict[str, Any]:
    return {
        **component(label, "app", needs),
        "packages": [],
        "exact_modules": [f"native.app.{label}"],
        "public": public,
    }


def _findings(
    root: Path, core: Path, body: str, needs: tuple[str, ...], back: str, facade: str, hidden: bool
) -> tuple[dict[str, str], set[tuple[str, str, str, str]]]:
    debug = "impl std::fmt::Debug for Y {\n    fn fmt(&self, f: &mut std::fmt::Formatter<'_>)"
    provider = (
        "pub struct Y;\n\nimpl PartialEq for Y {\n    fn eq(&self, _: &Y) -> bool {\n        true\n"
        f"    }}\n}}\n\n{debug} -> std::fmt::Result {{\n"
        f'        f.write_str("y")\n    }}\n}}\n'
        f"\nimpl Y {{\n    pub fn write_fmt(&self, _: std::fmt::Arguments<'_>) {{}}\n}}\n{back}"
    )
    published = ["native.app.c:make", *(["native.app.c:Y"] if facade else [])]
    result = validate(
        repository(
            root,
            core,
            {
                "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\n",
                "crates/app/src/a.rs": f"pub fn same() -> bool {{\n{body}}}\n",
                "crates/app/src/b.rs": provider,
                "crates/app/src/c.rs": f"{facade}pub fn make() -> crate::b::Y {{\n"
                "    crate::b::Y\n}\n",
            },
            components=(
                component("base", "base_crate"),
                {
                    **component("root", "app", ("a", "b", "c")),
                    "packages": [],
                    "exact_modules": ["native.app", "native.app.cargo_toml"],
                },
                _part("a", needs, ["native.app.a:same"]),
                _part("b", ("a",) if back else (), [] if hidden else ["native.app.b:Y"]),
                _part("c", ("b",), published),
            ),
            rules=RULES,
        )
    )
    frame = result["frame"]
    rows = {
        (name, row["source"], row["target"], row["cause"])
        for name, found in frame["details"].items()
        for row in found
    }
    return {rule["id"]: statuses(result)[rule["id"]] for rule in RULES}, rows


BACK = "\npub fn back() -> bool {\n    crate::a::same()\n}\n"
SHAPES = {
    "no-grant": (("c",), "", "", False, {"REQUIRES": "FAIL"}),
    "hidden": (("c", "b"), "", "", True, {"BOUNDARY": "FAIL"}),
    "grant": (
        ("c", "b"),
        "",
        "",
        False,
        {"REQUIRES": "PASS", "BOUNDARY": "PASS", "MODULE-CYCLE": "PASS"},
    ),
    "cycle": (("c", "b"), BACK, "", False, {"MODULE-CYCLE": "FAIL"}),
    "facade": (("c",), "", "pub use crate::b::Y;\n", False, {}),
}


@pytest.mark.parametrize("form", FORMS)
@pytest.mark.parametrize("shape", SHAPES)
def test_each_rule_reads_the_macro_operation_as_the_written_one(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, shape: str, form: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    *parts, expected = SHAPES[shape]
    bodies = (EXPANDED, FORMS[form][1]) if (shape, form) == ("facade", "assert_eq") else FORMS[form]
    written, macro = (
        _findings(tmp_path / f"form{index}", release_core, body, *parts)
        for index, body in enumerate(bodies)
    )
    assert macro == written
    assert expected.items() <= macro[0].items(), macro


def test_a_macro_call_on_a_trait_object_is_a_window(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    written = _run('crate::c::put().write_fmt(format_args!("x"));')
    found = {}
    for name, source in (("written", written), ("macro", DYNAMIC)):
        result = validate(_workspace(tmp_path / name, release_core, {"dynamic": source}))
        found[name] = (statuses(result)["NO-DYNAMIC"], statuses(result)["WINDOWS-ACCEPTED"])
    assert found == {"written": ("FAIL", "FAIL"), "macro": ("FAIL", "FAIL")}
