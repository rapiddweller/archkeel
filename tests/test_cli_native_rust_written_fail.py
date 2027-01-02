# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Without compiler facts, a direct rule decides from the written code (#3118, AD-4107)."""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import APP, BASE, component, repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="the core reads Cargo")

RULES = (
    rule(
        "NO-USE",
        "forbidden_dependency",
        source="native.app.a",
        source_match="prefix",
        target="native.app.b",
        target_match="prefix",
        include_type_checking=True,
    ),
    rule("REQUIRES", "complete_requires"),
    rule(
        "SIBLINGS",
        "sibling_isolation",
        members=["native.app.a", "native.app.b"],
        include_type_checking=True,
    ),
)
# (name, source of the module `a`, whether it writes a path to `b`)
PLANTS = [
    ("import", "use crate::b::make;\npub fn f() { make() }\n", True),
    ("path", "pub fn f() { crate::b::make() }\n", True),
    ("path through the parent", "pub fn f() { super::b::make() }\n", True),
    ("no use", "pub fn f() {}\n", False),
    ("re-export", "pub use crate::b::make;\n", True),
    ("conditional import", "#[cfg(windows)]\nuse crate::b::make;\n", True),
    ("conditional file", "#![cfg(windows)]\nuse crate::b::make;\n", True),
    ("macro body", "macro_rules! m { () => { crate::b::make() } }\npub fn f() { m!() }\n", True),
    ("macro argument", "pub fn f() { stringify!(crate::b::make()); }\n", True),
]


@pytest.mark.parametrize(("source", "written"), [p[1:] for p in PLANTS], ids=[p[0] for p in PLANTS])
@pytest.mark.parametrize("granted", [False, True])
def test_a_direct_rule_decides_from_written_code_without_compiler_facts(
    tmp_path: Path, core_binary: Path, source: str, written: bool, granted: bool
) -> None:
    files = {
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n",
        "crates/app/src/a.rs": source,
        "crates/app/src/b.rs": "pub fn make() {}\n",
    }
    parts = (
        {**component("b", "app.b"), "public": ["native.app.b:make"]},
        component("a", "app.a", ("b",) if granted else ()),
    )
    root = repository(tmp_path, core_binary, files, parts, RULES)
    # Only a direct rule decides PASS from the written code. The other two need the compiler.
    no_use, others = ("FAIL", "FAIL") if written else ("PASS", "UNKNOWN")
    # A grant names an operation, and only the compiler binds the used item: no verdict.
    requires = "UNKNOWN" if granted else others
    found = statuses(validate(root, allow_build=False))
    assert [found[name] for name in ("NO-USE", "REQUIRES", "SIBLINGS")] == [
        no_use,
        requires,
        others,
    ]


X = "pub mod x { pub fn make() {} pub mod y { pub fn make() {} } }\n"
GATE = '#[cfg(feature = "x")]\n'
USE = '#[cfg(not(feature = "x"))]\npub use crate::c::x;\n'
# (name, source of the module `a`, source of the module `b`)
INLINE = [
    ("plain", "pub fn f() { crate::b::x::make() }\n", X),
    ("plain nested", "pub fn f() { crate::b::x::y::make() }\n", X),
    ("cfg", "pub fn f() { crate::b::x::make() }\n", GATE + X + USE),
    ("cfg, use of the module", "use crate::b::x;\n", GATE + X + USE),
    ("cfg, use of the item", "use crate::b::x::make;\n", GATE + X + USE),
    ("cfg, glob", "use crate::b::x::*;\n", GATE + X + USE),
    ("cfg, super", "pub fn f() { super::b::x::make() }\n", GATE + X + USE),
    ("cfg without another x", "pub fn f() { crate::b::x::make() }\n", GATE + X),
    ("outer cfg", "pub fn f() { crate::b::x::y::make() }\n", GATE + X + USE),
    (
        "inner cfg",
        "pub fn f() { crate::b::x::y::make() }\n",
        X.replace("pub mod y", '#[cfg(feature = "x")] pub mod y'),
    ),
    (
        "cfg_attr",
        "pub fn f() { crate::b::x::make() }\n",
        '#[cfg_attr(windows, cfg(feature = "x"))]\n' + X,
    ),
    ("source in cfg", GATE + "mod s { pub fn f() { crate::b::make() } }\n", X),
]


@pytest.mark.parametrize(("a", "b"), [p[1:] for p in INLINE], ids=[p[0] for p in INLINE])
def test_a_written_path_into_a_conditional_inline_module_fails(
    tmp_path: Path, core_binary: Path, a: str, b: str
) -> None:
    """A `cfg` does not hide a written path: one build of the source has the use."""
    files = {
        "crates/app/Cargo.toml": '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n'
        "[features]\nx = []\n",
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\n",
        "crates/app/src/a.rs": a,
        "crates/app/src/b.rs": b + "pub fn make() {}\n",
        "crates/app/src/c.rs": X,
    }
    parts = (component("b", "app.b"), component("a", "app.a"))
    root = repository(tmp_path, core_binary, files, parts, RULES)
    assert statuses(validate(root, allow_build=False))["NO-USE"] == "FAIL"


# (name, the `mod` line in `lib.rs`, other files, the path in `a`)
NO_FRAME = [
    ("loaded twice", '#[path = "b/mod.rs"]\npub mod d;\n', {}, "crate::d::make()"),
    ("outside the crate", '#[path = "../../shared.rs"]\npub mod d;\n', {}, "crate::d::make()"),
    ("not UTF-8", "pub mod d;\n", {"crates/app/src/d.rs": "NOT UTF-8"}, "crate::d::make()"),
    (
        "two files",
        "pub mod d;\n",
        {"crates/app/src/d.rs": "", "crates/app/src/d/mod.rs": ""},
        "crate::d::make()",
    ),
    ("missing", "pub mod d;\n", {}, "crate::d::make()"),
    (
        "in an inline module",
        'pub mod x {\n#[path = "../b/mod.rs"]\npub mod d;\n}\n',
        {},
        "crate::x::d::make()",
    ),
]


@pytest.mark.parametrize(
    ("line", "extra", "path"), [p[1:] for p in NO_FRAME], ids=[p[0] for p in NO_FRAME]
)
def test_a_written_path_to_a_module_of_another_component_fails(
    tmp_path: Path, core_binary: Path, line: str, extra: dict[str, str], path: str
) -> None:
    """`app` declares the module, and `a` has no right to `app`."""
    files = {
        "crates/shared.rs": "pub fn make() {}\n",
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n" + line,
        "crates/app/src/a.rs": f"pub fn f() {{ {path} }}\n",
        "crates/app/src/b/mod.rs": "pub fn make() {}\n",
        **extra,
    }
    parts = (
        {**component("b", "app.b"), "public": ["native.app.b:make"]},
        component("a", "app.a", ("b",)),
        component("app", "app"),
    )
    root = repository(tmp_path, core_binary, files, parts, (rule("REQUIRES", "complete_requires"),))
    if "NOT UTF-8" in extra.values():
        (root / "crates/app/src/d.rs").write_bytes(b"pub fn make() {} // \xff\n")
        commit_tree(root)
    assert statuses(validate(root, allow_build=False))["REQUIRES"] == "FAIL"


def test_a_written_import_from_another_crate_fails(tmp_path: Path, core_binary: Path) -> None:
    """The first name is a dependency of Cargo.toml."""
    rules = (
        rule(
            "NO-USE",
            "forbidden_dependency",
            source="native.app",
            source_match="prefix",
            target="native.base_crate",
            target_match="prefix",
            include_type_checking=True,
        ),
        rule("REQUIRES", "complete_requires"),
    )
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(tmp_path, core_binary, components=parts, rules=rules)
    found = statuses(validate(root, allow_build=False))
    assert (found["NO-USE"], found["REQUIRES"]) == ("FAIL", "FAIL")


@pytest.mark.parametrize(("back", "verdict"), [("super::a::f()", "FAIL"), ("", "UNKNOWN")])
def test_written_imports_close_a_cycle_without_compiler_facts(
    tmp_path: Path, core_binary: Path, back: str, verdict: str
) -> None:
    files = {
        "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n",
        "crates/app/src/a.rs": "pub fn f() { crate::b::g() }\n",
        "crates/app/src/b.rs": f"pub fn g() {{ {back} }}\n",
    }
    cycles = (rule("CYCLES", "no_component_cycles", level="module"),)
    root = repository(tmp_path, core_binary, files, rules=cycles)
    assert statuses(validate(root, allow_build=False))["CYCLES"] == verdict


def _direct_rules(tmp_path: Path, core: Path, files: dict[str, str], *pairs: str) -> dict[str, str]:
    """Without and with a build, the verdict of `source > target` for each pair of modules."""
    rules = [
        rule(
            f"NO-{number}",
            "forbidden_dependency",
            source=f"native.app.{pair.split('>')[0]}",
            target=f"native.app.{pair.split('>')[1]}",
            include_type_checking=True,
        )
        for number, pair in enumerate(pairs)
    ]
    sources = {f"crates/app/src/{name}.rs": text + "\n" for name, text in files.items()}
    root = repository(tmp_path, core, sources, (component("app", "app"),), rules)
    runs = [statuses(validate(root, allow_build=build)) for build in (False, True)]
    return {
        pair: " ".join(found[f"NO-{number}"] for found in runs) for number, pair in enumerate(pairs)
    }


NET = "impl crate::model::Port { pub fn connect() {} pub fn open<T>() {}"
NET += " pub const MAX: u8 = 1; pub fn close(_: u8) {} }\n"
NET += "impl crate::model::Plug for u8 { fn plug() {} fn close(_: u8) {} }"
MODEL = "pub struct Port; pub type Socket = Port; pub trait Plug { fn plug(); fn close(_: u8); }"


@needs_rustc_dev
@pytest.mark.parametrize(
    "call",
    [
        "crate::model::Port::connect()",
        "crate::model::Port::open::<u16>()",
        "<crate::model::Port>::connect()",
        "crate::model::Socket::open::<u16>()",
        "<u8 as crate::model::Plug>::plug()",
        "vec![crate::model::Port::connect()]",
        "[1].map(crate::model::Port::close)",
        "[1].map(<u8 as crate::model::Plug>::close)",
        "vec![crate::model::Port::close]",
        "crate::model::Port::MAX",
    ],
)
def test_an_associated_call_stays_open_for_a_module_that_declares_the_name(
    tmp_path: Path, core_binary: Path, call: str
) -> None:
    files = {"lib": "pub mod cli; pub mod model; pub mod net; pub mod other;", "model": MODEL}
    files |= {"net": NET, "other": "pub fn unused() {}"}
    files["cli"] = f"pub fn run() {{ let _ = {call}; let _ = Vec::<u8>::new(); }}"
    assert _direct_rules(tmp_path, core_binary, files, "cli>net", "cli>other") == {
        "cli>net": "UNKNOWN FAIL",
        "cli>other": "PASS PASS",
    }


@needs_rustc_dev
def test_a_use_in_a_block_counts_only_in_this_block(tmp_path: Path, core_binary: Path) -> None:
    files = {
        "lib": "pub mod cli; pub mod left; pub mod right;",
        "cli": "pub fn a() { use crate::left as io; io::tcp::send(); }\n"
        "pub fn b() { use crate::right as io; io::udp::flush(); }",
    }
    for side in ("left", "right"):
        files[side] = "pub mod tcp; pub mod udp;"
        files[f"{side}/tcp"] = "pub fn send() {}"
        files[f"{side}/udp"] = "pub fn flush() {}"
    pairs = ("cli>left.tcp", "cli>right.udp", "cli>left.udp", "cli>right.tcp")
    found = _direct_rules(tmp_path, core_binary, files, *pairs)
    # The path `io::udp` is not in the block of `left`. Its call name keeps the rule open.
    assert found == {
        "cli>left.tcp": "FAIL FAIL",
        "cli>right.udp": "FAIL FAIL",
        "cli>left.udp": "UNKNOWN PASS",
        "cli>right.tcp": "UNKNOWN PASS",
    }


@needs_rustc_dev
def test_a_group_of_imports_in_macro_tokens_is_not_read(tmp_path: Path, core_binary: Path) -> None:
    route = "macro_rules! route { ($n:ident) => {{ use crate::{$n as api}; api::send() }}; }"
    item = "macro_rules! item { ($i:item) => { $i } }\nitem!(use crate::{net as api};);\n"
    files = {
        "lib": "#[macro_use] pub mod mac;\npub mod arg; pub mod cli; pub mod cold; pub mod net;",
        "mac": route,
        "arg": item + "pub fn f() { api::send(); }",
        "cli": "pub fn f() { route!(net); }",
        "cold": '#[cfg(target_os = "none")]\npub fn f() { route!(net); }',
        "net": "pub fn send() {}",
    }
    assert _direct_rules(
        tmp_path, core_binary, files, "arg>net", "cli>net", "cold>net", "mac>net"
    ) == {
        "arg>net": "UNKNOWN FAIL",
        "cli>net": "UNKNOWN FAIL",
        "cold>net": "UNKNOWN UNKNOWN",
        "mac>net": "UNKNOWN UNKNOWN",
    }


@needs_rustc_dev
@pytest.mark.parametrize(
    ("body_a", "body_b"),
    [
        ("pub fn a() { io::tcp::send(); }", "pub fn b() { io::udp::flush(); }"),
        ("pub fn a(_: io::tcp::In) {}", "pub fn b(_: io::udp::Out) {}"),
    ],
)
def test_a_path_through_two_imports_of_one_name_is_not_clear(
    tmp_path: Path, core_binary: Path, body_a: str, body_b: str
) -> None:
    files = {
        "lib": "pub mod cli; pub mod left; pub mod right;",
        "cli": "#[cfg(unix)] use crate::left as io;\n#[cfg(not(unix))] use crate::right as io;\n"
        f"#[cfg(unix)] {body_a}\n#[cfg(not(unix))] {body_b}",
    }
    for side in ("left", "right"):
        files[side] = "pub mod tcp; pub mod udp;"
        files[f"{side}/tcp"] = "pub struct In; pub fn send() {}"
        files[f"{side}/udp"] = "pub struct Out; pub fn flush() {}"
    pairs = ("cli>left.tcp", "cli>right.udp", "cli>left.udp", "cli>right.tcp")
    found = _direct_rules(tmp_path, core_binary, files, "cli>left", "cli>right", *pairs)
    without = {pair: verdicts.split()[0] for pair, verdicts in found.items()}
    assert without == {"cli>left": "FAIL", "cli>right": "FAIL"} | dict.fromkeys(pairs, "UNKNOWN")
    # The build keeps both written `use` edges (#3263) while calls/type paths follow the host build.
    assert [found[pair].split()[1] for pair in ("cli>left", "cli>right")] == ["FAIL", "FAIL"]
    assert [found[pair].split()[1] for pair in pairs] == ["FAIL", "PASS", "PASS", "PASS"]


def test_two_imports_of_one_target_stay_one_edge(tmp_path: Path, core_binary: Path) -> None:
    files = {
        "lib": "pub mod cli; pub mod left; pub mod hub;",
        "hub": "pub use crate::left;",
        "left": "pub mod tcp;",
        "left/tcp": "pub fn send() {}",
        "cli": "#[cfg(unix)] use crate::left as io;\n"
        "#[cfg(not(unix))] use crate::hub::left as io;\n"
        "pub fn a() { io::tcp::send(); }",
    }
    found = _direct_rules(tmp_path, core_binary, files, "cli>left.tcp")
    assert found["cli>left.tcp"].split()[0] == "FAIL"


@pytest.mark.parametrize(
    ("tokens", "expected"),
    [
        (
            'pub struct A { #[serde(deserialize_with = "crate::http::present")] pub a: u8 }',
            "FAIL",
        ),
        ('"crate::http::present"', "PASS"),
        ('kind = "crate::http::present"', "PASS"),
    ],
    ids=["attribute", "argument", "named argument"],
)
def test_a_path_in_an_attribute_string_of_a_macro_call_is_an_edge(
    tmp_path: Path, core_binary: Path, tokens: str, expected: str
) -> None:
    files = {
        "lib": "#[macro_use] pub mod mac;\npub mod cli; pub mod http;",
        "mac": "macro_rules! object { ($($token:tt)*) => {}; }",
        "http": "pub fn present() {}",
        "cli": f"object! {{ {tokens} }}",
    }
    found = _direct_rules(tmp_path, core_binary, files, "cli>http")
    assert found["cli>http"].split()[0] == expected


def test_a_static_of_a_module_that_a_macro_reexports_is_no_pass(
    tmp_path: Path, core_binary: Path
) -> None:
    files = {
        "lib": "#[macro_use] pub mod mac;\npub mod cli; pub mod http; pub mod y;",
        "mac": "macro_rules! fill { ($name:ident) => { pub use crate::$name; }; }",
        "y": "fill!(http);",
        "http": "pub static COUNTER: u8 = 1;",
        "cli": "pub fn f() -> u8 { crate::y::http::COUNTER }",
    }
    found = _direct_rules(tmp_path, core_binary, files, "cli>http")
    assert found["cli>http"].split()[0] == "UNKNOWN"


def test_an_unread_export_does_not_hide_a_declared_function(
    tmp_path: Path, core_binary: Path
) -> None:
    files = {
        "lib": "#[macro_use] pub mod mac;\npub mod cli; pub mod http; pub mod y;",
        "mac": "macro_rules! fill { ($name:ident) => { pub use crate::$name; }; }",
        "y": "fill!(http); pub fn concrete() {}",
        "http": "pub static COUNTER: u8 = 1;",
        "cli": "pub fn f() { crate::y::concrete() }",
    }
    found = _direct_rules(tmp_path, core_binary, files, "cli>http", "cli>y")
    assert found["cli>http"].split()[0] == "PASS"
    assert found["cli>y"].split()[0] == "FAIL"


@pytest.mark.parametrize(
    ("expression", "expected"),
    [
        ("Port::connect()", "UNKNOWN"),
        ("Port::<u8>::connect()", "UNKNOWN"),
        ("Port::<fn() -> u8>::connect()", "UNKNOWN"),
        ("<Port<u8>>::connect()", "UNKNOWN"),
        ("Port::<Vec<u8>>::connect()", "UNKNOWN"),
        ("Port::<u8>::other()", "PASS"),
        ("Vec::<u8>::new()", "PASS"),
    ],
)
def test_macro_call_keeps_the_open_name_across_a_generic_holder(
    tmp_path: Path, core_binary: Path, expression: str, expected: str
) -> None:
    # salsa 0.28.7, src/interned.rs:345. The impl lives outside the type's module.
    result = "Vec<u8>" if expression == "Port::connect()" else "_"
    files = {
        "crates/app/src/lib.rs": "pub mod a; pub mod b; pub mod model;\n",
        "crates/app/src/a.rs": (
            f"use crate::model::Port;\npub fn run() {{ let _: {result} = vec![{expression}]; }}\n"
        ),
        "crates/app/src/model.rs": (
            "pub struct Port<T = u8>(pub T);\nimpl<T> Port<T> { pub fn other() -> u8 { 0 } }\n"
        ),
        "crates/app/src/b.rs": (
            "use crate::model::Port;\n"
            "impl<T> Port<T> { pub fn connect() -> T { panic!() } }\n"
            "pub fn new() {}\n"
        ),
    }
    parts = tuple(component(name, f"app.{name}") for name in ("a", "b", "model"))
    root = repository(tmp_path, core_binary, files, parts, RULES)
    assert statuses(validate(root, allow_build=False))["NO-USE"] == expected


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("caller", "FAIL"),
        ("a", "UNKNOWN"),
    ],
)
def test_repeated_path_keeps_the_macro_definition_open(
    tmp_path: Path, core_binary: Path, source: str, expected: str
) -> None:
    # serde 1.0.230 src/core/ser/mod.rs:148 uses this separator in a supertrait bound.
    files = {
        "crates/app/src/lib.rs": "#[macro_use] pub mod a; pub mod b; pub mod caller;\n",
        "crates/app/src/a.rs": (
            "macro_rules! bound { ($($path:ident)::+) => { pub trait Bound: $($path)::+ {} }; }\n"
        ),
        "crates/app/src/b.rs": "pub trait Other {}\n",
        "crates/app/src/caller.rs": "bound!(crate::b::Other);\n",
    }
    direct = rule(
        "NO-USE",
        "forbidden_dependency",
        source=f"native.app.{source}",
        target="native.app.b",
        include_type_checking=True,
    )
    root = repository(tmp_path, core_binary, files, (component("app", "app"),), [direct])
    actual = statuses(validate(root, allow_build=False))["NO-USE"]
    assert actual == expected


@needs_rustc_dev
@pytest.mark.parametrize(
    ("cli", "expected"),
    [
        ("#[cfg(windows)]\nuse crate::plain::g;", "FAIL FAIL"),
        ("#[cfg(windows)]\npub use crate::plain::g;", "FAIL FAIL"),
        ("#[cfg(windows)]\nmod win { use crate::plain::g; }", "FAIL FAIL"),
        ("#[cfg(unix)] use crate::other::h; #[cfg(windows)] use crate::plain::g;", "FAIL FAIL"),
        ("#[cfg(windows)] use crate::plain::g; pub fn f() { crate::other::h(); }", "FAIL FAIL"),
        (
            "#[cfg(windows)] pub fn f() { crate::plain::g(); }\n"
            "#[cfg(windows)] mod win { use crate::plain::g; }",
            "FAIL FAIL",
        ),
        ("#[cfg(windows)]\npub fn f() { crate::plain::g(); }", "FAIL PASS"),
        ("#[cfg(windows)]\npub fn f(_: crate::plain::T) {}", "FAIL PASS"),
    ],
    ids=[
        "use",
        "pub use",
        "inline mod with use",
        "same line cfg use",
        "same line cfg use beside call",
        "path before cfg use",
        "call",
        "type path",
    ],
)
def test_a_conditional_written_use_fails_with_compiler_facts(
    tmp_path: Path, core_binary: Path, cli: str, expected: str
) -> None:
    """AD-2406 (2026-12-26, #3263): written `use` under `cfg(windows)` fails in both modes."""
    files = {
        "lib": "pub mod cli; pub mod plain; pub mod other;",
        "plain": "pub struct T; pub fn g() {}",
        "other": "pub fn h() {}",
        "cli": cli,
    }
    expected_other = "FAIL FAIL" if "crate::other::h" in cli else "PASS PASS"
    assert _direct_rules(tmp_path, core_binary, files, "cli>plain", "cli>other") == {
        "cli>plain": expected,
        "cli>other": expected_other,
    }


@needs_rustc_dev
@pytest.mark.parametrize(
    ("facade", "cli", "forbidden", "expected"),
    [
        (
            "pub use crate::plain::g;",
            "#[cfg(windows)]\nuse crate::facade::g;",
            "cli>facade",
            "FAIL FAIL",
        ),
        (
            "pub use crate::plain as p;",
            "#[cfg(windows)]\nuse crate::facade::p::g;",
            "cli>facade",
            "FAIL FAIL",
        ),
        (
            "pub use crate::plain::g;",
            "use crate::facade::g;\npub fn f() { g(); }",
            "cli>plain",
            "UNKNOWN PASS",
        ),
        (
            "pub use crate::plain as p;",
            "#[allow(unused_imports)]\nuse crate::facade::p;",
            "cli>plain",
            "PASS PASS",
        ),
    ],
    ids=[
        "cfg item reexport",
        "cfg module reexport",
        "compiled item reexport keeps facade boundary",
        "compiled module reexport keeps facade boundary",
    ],
)
def test_a_conditional_use_through_facade_keeps_the_facade_edge_with_compiler_facts(
    tmp_path: Path,
    core_binary: Path,
    facade: str,
    cli: str,
    forbidden: str,
    expected: str,
) -> None:
    """#3263: `#[cfg(windows)] use` through a facade keeps the facade edge, while compiled
    re-exports do not leak a bypass edge to the underlying origin module."""
    files = {
        "lib": "pub mod cli; pub mod facade; pub mod plain;",
        "plain": "pub fn g() {}",
        "facade": facade,
        "cli": cli,
    }
    assert _direct_rules(tmp_path, core_binary, files, forbidden) == {forbidden: expected}


@needs_rustc_dev
def test_compiled_glob_over_empty_reexported_module_keeps_facade_boundary(
    tmp_path: Path, core_binary: Path
) -> None:
    """#3263: a compiled glob over a re-exported module without public items emits only the facade
    hop in compiler facts and must not leak the syntax-resolved target module."""
    files = {
        "lib": "pub mod cli; pub mod facade; pub mod plain;",
        "plain": "",
        "facade": "pub use crate::plain as p;",
        "cli": "#[allow(unused_imports)]\nuse crate::facade::p::*;",
    }
    assert _direct_rules(tmp_path, core_binary, files, "cli>plain") == {"cli>plain": "FAIL PASS"}


@needs_rustc_dev
def test_compiled_external_crate_reexport_keeps_facade_boundary(
    tmp_path: Path, core_binary: Path
) -> None:
    """#3263: a compiled external-crate re-export through a facade must not leak the external crate
    into the consumer module under `external_dependency_scope`."""
    files = {
        "vendor/leaf/Cargo.toml": BASE.replace("base-crate", "leaf"),
        "vendor/leaf/src/lib.rs": "pub fn call() {}\n",
        "crates/app/Cargo.toml": APP + 'leaf = { path = "../../vendor/leaf" }\n',
        "crates/app/src/lib.rs": "pub mod cli; pub mod facade;\n",
        "crates/app/src/facade.rs": "pub use leaf::call;\n",
        "crates/app/src/cli.rs": "use crate::facade::call;\npub fn f() { call(); }\n",
    }
    parts = (
        component("cli", "app.cli"),
        component("facade", "app.facade"),
        component("app", "app"),
    )
    rules = (
        rule(
            "LEAF-SCOPE",
            "external_dependency_scope",
            dependency="leaf",
            allowed_sources=["native.app.facade"],
        ),
    )
    root = repository(tmp_path, core_binary, files, parts, rules)
    assert statuses(validate(root, allow_build=True))["LEAF-SCOPE"] == "PASS"


@needs_rustc_dev
def test_a_conditional_file_mod_keeps_its_written_use_with_compiler_facts(
    tmp_path: Path, core_binary: Path
) -> None:
    """AD-2406 (2026-12-26, #3263): a `#[cfg(windows)] mod` file keeps its written `use` edge."""
    files = {
        "crates/app/src/lib.rs": "pub mod cli; pub mod plain; pub mod other;\n",
        "crates/app/src/plain.rs": "pub fn g() {}\n",
        "crates/app/src/other.rs": "pub fn h() {}\n",
        "crates/app/src/cli.rs": "#[cfg(windows)]\npub mod win;\n",
        "crates/app/src/cli/win.rs": "use crate::plain::g;\n",
    }
    rules = [
        rule(
            "CLI-PLAIN",
            "forbidden_dependency",
            source="native.app.cli",
            source_match="prefix",
            target="native.app.plain",
            target_match="prefix",
            include_type_checking=True,
        ),
        rule(
            "CLI-OTHER",
            "forbidden_dependency",
            source="native.app.cli",
            source_match="prefix",
            target="native.app.other",
            target_match="prefix",
            include_type_checking=True,
        ),
    ]
    root = repository(tmp_path, core_binary, files, (component("app", "app"),), rules)
    for allow_build in (False, True):
        found = statuses(validate(root, allow_build=allow_build))
        assert (found["CLI-PLAIN"], found["CLI-OTHER"]) == ("FAIL", "PASS")


@needs_rustc_dev
def test_a_conditional_written_use_does_not_fail_when_granted(
    tmp_path: Path, core_binary: Path
) -> None:
    """An allowed conditional `use` stays PASS with compiler facts while an ungranted one fails."""
    files = {
        "crates/app/src/lib.rs": "pub mod cli; pub mod plain;\n",
        "crates/app/src/plain.rs": "pub fn g() {}\n",
        "crates/app/src/cli.rs": "#[cfg(windows)]\nuse crate::plain::g;\n",
    }
    granted = (
        {**component("plain", "app.plain"), "public": ["native.app.plain:g"]},
        component("cli", "app.cli", ("plain",)),
        component("app", "app"),
    )
    denied = (
        {**component("plain", "app.plain"), "public": ["native.app.plain:g"]},
        component("cli", "app.cli"),
        component("app", "app"),
    )
    rules = (rule("REQUIRES", "complete_requires"),)
    root_granted = repository(tmp_path / "granted", core_binary, files, granted, rules)
    root_denied = repository(tmp_path / "denied", core_binary, files, denied, rules)
    assert statuses(validate(root_granted, allow_build=True))["REQUIRES"] == "PASS"
    assert statuses(validate(root_denied, allow_build=False))["REQUIRES"] == "FAIL"
    assert statuses(validate(root_denied, allow_build=True))["REQUIRES"] == "FAIL"


@needs_rustc_dev
@pytest.mark.skipif(sys.platform == "win32", reason="symlinks need POSIX permissions")
@pytest.mark.parametrize(
    ("case", "expected_no_build", "expected_build"),
    [
        ("plain", ("FAIL", "FAIL"), ("FAIL", "FAIL")),
        ("link_ignored_file", ("FAIL", "FAIL"), ("FAIL", "FAIL")),
        ("link_ignored_dir", ("FAIL", "FAIL"), ("FAIL", "FAIL")),
        ("link_tracked_outside_root", ("FAIL", "FAIL"), ("FAIL", "FAIL")),
        ("link_clean_control", ("PASS", "UNKNOWN"), ("UNKNOWN", "UNKNOWN")),
    ],
)
def test_linked_module_files_preserve_written_imports_and_hold_clean_links(
    tmp_path: Path,
    core_binary: Path,
    case: str,
    expected_no_build: tuple[str, str],
    expected_build: tuple[str, str],
) -> None:
    """#3114 & #3329: linked modules keep written `use` failures and hold clean linked controls."""
    files = {
        "crates/app/src/lib.rs": "pub mod domain;\npub mod http;\n",
        "crates/app/src/http.rs": "pub fn send() {}\n",
        "crates/app/src/domain/mod.rs": "pub mod gen;\n",
    }
    if case == "plain":
        files["crates/app/src/domain/gen.rs"] = "use crate::http::send;\npub fn run() { send(); }\n"
    elif case in ("link_ignored_file", "link_ignored_dir", "link_clean_control"):
        files[".gitignore"] = "gen/\n"
    elif case == "link_tracked_outside_root":
        files["outside/gen.rs"] = "use crate::http::send;\npub fn run() { send(); }\n"
    parts = (
        {**component("http", "app.http"), "public": ["native.app.http:send"]},
        component("domain", "app.domain"),
        component("app", "app"),
    )
    rules = (
        rule("REQUIRES", "complete_requires"),
        rule(
            "NO-HTTP",
            "forbidden_dependency",
            source="native.app.domain",
            source_match="prefix",
            target="native.app.http",
            target_match="prefix",
            include_type_checking=True,
        ),
    )
    root = repository(tmp_path, core_binary, files, parts, rules)
    if case == "link_ignored_file":
        (root / "gen").mkdir(parents=True, exist_ok=True)
        (root / "gen/gen.rs").write_text("use crate::http::send;\npub fn run() { send(); }\n")
        os.symlink(root / "gen/gen.rs", root / "crates/app/src/domain/gen.rs")
        commit_tree(root)
    elif case == "link_ignored_dir":
        (root / "gen").mkdir(parents=True, exist_ok=True)
        (root / "gen/mod.rs").write_text("use crate::http::send;\npub fn run() { send(); }\n")
        os.symlink(root / "gen", root / "crates/app/src/domain/gen")
        commit_tree(root)
    elif case == "link_tracked_outside_root":
        os.symlink(root / "outside/gen.rs", root / "crates/app/src/domain/gen.rs")
        commit_tree(root)
    elif case == "link_clean_control":
        (root / "gen").mkdir(parents=True, exist_ok=True)
        (root / "gen/gen.rs").write_text("pub fn ok() {}\n")
        os.symlink(root / "gen/gen.rs", root / "crates/app/src/domain/gen.rs")
        commit_tree(root)
    for allow_build, expected in ((False, expected_no_build), (True, expected_build)):
        found = statuses(validate(root, allow_build=allow_build))
        assert (found["NO-HTTP"], found["REQUIRES"]) == expected
