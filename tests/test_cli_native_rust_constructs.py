# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rust construct rules use written and compiler-bound evidence (AD-2000)."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import APP, APP_SOURCE, BASE, component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev


def policy(kind: str) -> dict[str, object]:
    return rule(kind, "forbidden_construct", source="native.app", constructs=[kind])


def compiled(root: Path, *flags: str) -> None:
    subprocess.run(
        ["cargo", "check", "--offline", "--locked", "--quiet", "-p", "app", *flags],
        cwd=root / "crates",
        check=True,
    )


def test_a_macro_expansion_is_a_window_not_a_written_unsafe(release_core: Path, tmp_path: Path):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/src/lib.rs": APP_SOURCE
            + """
macro_rules! dereference { ($p:expr) => { unsafe { *$p } }; }
pub fn generated() -> u8 { let value = 1u8; dereference!(&value as *const u8) }
""",
        },
        rules=(policy("rust_unsafe"),),
    )
    compiled(root)
    frame = validate(root)["frame"]
    assert frame["rules"]["rust_unsafe"][1] == "UNKNOWN", frame
    ids = frame["rule_windows"]["rust_unsafe"]["ids"]
    assert any(
        row["id"] in ids and row["diagnosis"] == "build_effect"
        for row in frame["windows"]["WINDOWS-ACCEPTED"]
    )
    assert not frame["violations"]


def test_feature_gates_and_module_lints_are_written(release_core: Path, tmp_path: Path):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/Cargo.toml": APP + "\n[features]\nextra = []\n",
            "crates/app/src/lib.rs": APP_SOURCE + '\n#[cfg(feature = "extra")]\nmod gated;\n',
            "crates/app/src/gated.rs": """#![allow(dead_code)]
#[expect(unused_variables)]
pub unsafe fn gated() {
    let unused = 1;
    let value = 1u8;
    let pointer = &raw const value;
    let _ = unsafe { *pointer };
}
struct Marker;
unsafe impl Send for Marker {}
""",
        },
        rules=tuple(policy(kind) for kind in ("rust_unsafe", "rust_allow", "rust_expect")),
    )
    compiled(root, "--features", "extra")
    frame = validate(root)["frame"]
    for kind in ("rust_unsafe", "rust_allow", "rust_expect"):
        assert frame["rules"][kind][1] == "FAIL", frame
    assert frame["violations"]["rust_unsafe"] == 3


def test_an_unsafe_dependency_outside_the_roots_does_not_count(release_core: Path, tmp_path: Path):
    root = repository(
        tmp_path,
        release_core,
        files={"crates/base/src/lib.rs": "pub fn make() {}\npub unsafe fn danger() {}\n"},
        components=(component("app", "app"),),
        rules=(policy("rust_unsafe"),),
    )
    compiled(root)
    config = root / "archkeel.toml"
    config.write_text(config.read_text().replace('roots = ["crates"]', 'roots = ["crates/app"]'))
    frame = validate(root)["frame"]
    assert frame["rules"]["rust_unsafe"][1] == "PASS", frame


def test_panic_and_unwrap_are_optional_written_policies(release_core: Path, tmp_path: Path):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/src/lib.rs": APP_SOURCE
            + """
pub fn stop() { let _ = Some(1).unwrap(); panic!("stop"); }
""",
        },
        rules=tuple(policy(kind) for kind in ("rust_panic", "rust_unwrap")),
    )
    compiled(root)
    frame = validate(root)["frame"]
    for kind in ("rust_panic", "rust_unwrap"):
        assert frame["rules"][kind][1] == "FAIL", frame


@pytest.mark.parametrize(
    ("kind", "source", "count"),
    [
        ("rust_unwrap", "pub fn raw() { let _ = Some(1).r#unwrap(); }", 1),
        ("rust_panic", 'pub fn raw() { std::r#panic!("stop"); }', 1),
        (
            "rust_allow",
            "#![r#allow(dead_code)]\n"
            "#[r#cfg_attr(all(), r#allow(unused_variables))]\npub fn raw() {}",
            2,
        ),
        (
            "rust_expect",
            '#[cfg_attr(all(), r#expect(unused_variables, reason = "probe"))]\n'
            "pub fn raw() { let unused = 1; }",
            1,
        ),
        ("rust_unsafe", "#[unsafe(no_mangle)]\npub fn exported() {}", 1),
        ("rust_unsafe", '#[unsafe(export_name = "probe_export")]\npub fn exported() {}', 1),
        (
            "rust_unsafe",
            "#[r#cfg_attr(all(), cfg_attr(all(), unsafe(no_mangle)))]\npub fn exported() {}",
            1,
        ),
        (
            "rust_unsafe",
            '#[cfg_attr(target_vendor = "apple", unsafe(link_section = "__TEXT,__ak_probe"))]\n'
            '#[cfg_attr(not(target_vendor = "apple"), unsafe(link_section = ".text.ak_probe"))]\n'
            "pub fn linked() {}",
            2,
        ),
        (
            "rust_unsafe",
            "pub unsafe trait Hook { unsafe fn call(); }\n"
            "pub struct Marker;\n"
            "unsafe impl Hook for Marker { unsafe fn call() {} }",
            4,
        ),
        (
            "rust_unsafe",
            'unsafe extern "C" { unsafe static LINKED: u8; unsafe fn linked(); }',
            3,
        ),
        ("rust_unsafe", 'pub type Callback = unsafe extern "C" fn();', 1),
    ],
)
def test_written_construct_spellings_compile(
    release_core: Path, tmp_path: Path, kind: str, source: str, count: int
):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/Cargo.toml": APP.replace('edition = "2021"', 'edition = "2024"'),
            "crates/app/src/lib.rs": source + "\n" + APP_SOURCE,
        },
        rules=(policy(kind),),
    )
    compiled(root)
    frame = validate(root)["frame"]
    assert frame["rules"][kind][1] == "FAIL", frame
    assert frame["violations"][kind] == count


def test_verbatim_syntax_cannot_prove_absence(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setenv("RUSTC_BOOTSTRAP", "1")
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/src/lib.rs": "#![feature(unsafe_binders)]\n"
            + APP_SOURCE
            + "pub type Binder = unsafe<'a> &'a u8;\n",
        },
        rules=(policy("rust_unsafe"),),
    )
    compiled(root)
    frame = validate(root)["frame"]
    assert frame["rules"]["rust_unsafe"][1] == "UNKNOWN", frame
    assert not frame["violations"]


def test_a_raw_unsafe_attribute_name_keeps_a_macro_window(release_core: Path, tmp_path: Path):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/base/Cargo.toml": BASE + "\n[lib]\nproc-macro = true\n",
            "crates/base/src/lib.rs": """
extern crate proc_macro;
use proc_macro::TokenStream;
#[proc_macro_attribute]
pub fn r#unsafe(_args: TokenStream, item: TokenStream) -> TokenStream { item }
""",
            "crates/app/src/lib.rs": """
use base_crate::r#unsafe;
#[r#unsafe(no_mangle)]
pub fn ordinary() {}
""",
        },
        rules=(policy("rust_unsafe"),),
    )
    compiled(root)
    frame = validate(root)["frame"]
    assert frame["rules"]["rust_unsafe"][1] == "UNKNOWN", frame
    assert not frame["violations"]
    assert frame["rule_windows"]["rust_unsafe"]["ids"]


@pytest.mark.parametrize("exclude_tests, expected", [(False, "FAIL"), (True, "PASS")])
def test_inline_test_code_follows_the_scan_scope(
    release_core: Path, tmp_path: Path, exclude_tests: bool, expected: str
):
    root = repository(
        tmp_path,
        release_core,
        files={
            "crates/app/src/lib.rs": APP_SOURCE + "\n#[cfg(test)]\nunsafe fn in_test() {}\n",
            "crates/app/tests/quality.rs": "pub unsafe fn in_test_file() {}\n",
        },
        rules=(policy("rust_unsafe"),),
    )
    compiled(root, "--tests")
    with (root / "archkeel.toml").open("a") as config:
        config.write(f"exclude_test_sources = {str(exclude_tests).lower()}\n")
    frame = validate(root)["frame"]
    assert frame["rules"]["rust_unsafe"][1] == expected, frame
    assert frame["violations"].get("rust_unsafe", 0) == (0 if exclude_tests else 2)


@needs_rustc_dev
def test_compiler_constructs_keep_their_type_and_identity(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    kinds = (
        "rust_numeric_cast",
        "rust_pointer_cast",
        "rust_other_cast",
        "rust_transmute",
        "rust_box_dyn_any",
        "rust_downcast",
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": APP_SOURCE
            + """
enum Flag { On }
struct Local;
impl Local { fn downcast(&self) {} }
pub fn signature() -> r#Box<dyn std::any::r#Any> { Box::new(1u8) }
pub fn examples() {
    let _ = Flag::On as u16 as u32 as u64;
    let _ = &1u8 as *const u8;
    let _ = std::mem::r#transmute::<u32, i32>;
    let boxed: Box<dyn std::any::Any> = Box::new(1u8);
    let _ = <dyn std::any::Any>::r#downcast_ref::<u8>(&*boxed);
    let _ = boxed.r#downcast::<u8>();
    Local.r#downcast();
}
""",
        },
        type_reach=True,
        rules=tuple(policy(kind) for kind in kinds),
    )
    without_types = validate(root, allow_build=False)["frame"]
    for kind in kinds:
        assert without_types["rules"][kind][1] == "UNKNOWN", kind
    frame = validate(root)["frame"]
    for kind in kinds:
        assert frame["rules"][kind][1] == "FAIL", kind
    for kind in ("rust_other_cast", "rust_pointer_cast"):
        assert frame["violations"][kind] == 1
    assert frame["violations"]["rust_numeric_cast"] == 2
    assert frame["violations"]["rust_box_dyn_any"] == 2
    assert frame["violations"]["rust_downcast"] == 2
