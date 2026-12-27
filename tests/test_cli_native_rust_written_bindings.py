# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler receipts keep variant routes and lexical macro bindings."""

import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

from core_support import SUFFIX
from rustc_dev_support import DRIVER_TOOLCHAIN, needs_rustc_dev

pytestmark = needs_rustc_dev

SOURCE = """
#[macro_use]
mod macros { macro_rules! lexical { () => { 1 } } }
mod provider { pub enum Choice { Unit, Tuple(u8), Record { v: u8 } } }
mod facade { pub(crate) use crate::provider::Choice as Public; }
mod client {
    use crate::facade::Public as Alias;
    pub fn run() {
        use Alias::{Unit, Tuple, Record};
        let _ = (Unit, Tuple(1), Record { v: 2 });
        let _ = lexical!();
        macro_rules! block { () => {} }
        block!();
    }
}
"""


def _receipt(
    tmp_path: Path,
    release_core: Path,
    text: str,
    proc_macro: str | None = None,
    fail_registry: bool = False,
):
    root = tmp_path.resolve()
    cache = root / "cache"
    channel = tomllib.loads(DRIVER_TOOLCHAIN.read_text())["toolchain"]["channel"]
    built = subprocess.run(
        [release_core, "prepare-rustc-facts"],
        env={**os.environ, "ARCHKEEL_FACTS_CACHE": str(cache)},
        capture_output=True,
        text=True,
        timeout=120,
    )
    assert built.returncode == 0, built.stderr
    digest = built.stdout.strip()
    driver = cache / f"{channel}-{digest}" / "target/release" / f"archkeel-rustc-facts{SUFFIX}"
    rustc = Path(
        subprocess.check_output(
            ["rustup", "which", "--toolchain", channel, "rustc"], text=True, timeout=10
        ).strip()
    )
    source = root / "lib.rs"
    source.write_text(text)
    facts, registry = root / "facts", root / "registry"
    facts.mkdir()
    registry.mkdir()
    if fail_registry:
        registry = root / "missing" / "registry"
    members = root / "members.tsv"
    members.write_text(f"{root.as_posix()}\t{source.as_posix()}\tother\n")
    lib = rustc.parent.parent / "lib"
    extra = []
    if proc_macro is not None:
        macro = root / "macro.rs"
        macro.write_text(proc_macro)
        suffix = (
            ".dll" if sys.platform == "win32" else ".dylib" if sys.platform == "darwin" else ".so"
        )
        library = root / f"libproc_hidden{suffix}"
        built_macro = subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "--crate-name",
                "proc_hidden",
                "--crate-type",
                "proc-macro",
                macro,
                "-o",
                library,
            ],
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert built_macro.returncode == 0, built_macro.stderr
        extra = ["--extern", f"proc_hidden={library}"]
    compiled = subprocess.run(
        [
            driver,
            rustc,
            "--crate-name",
            "probe",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--emit=metadata",
            *extra,
            source,
        ],
        cwd=root,
        env={
            **os.environ,
            "PATH": os.pathsep.join((str(rustc.parent), os.environ.get("PATH", ""))),
            "DYLD_LIBRARY_PATH": str(lib),
            "LD_LIBRARY_PATH": str(lib),
            "CARGO_MANIFEST_DIR": str(root),
            "AK_FACTS_DIR": str(facts),
            "AK_FACTS_CFG": "default",
            "AK_FACTS_DRIVER_SHA256": digest,
            "AK_FACTS_LOCK_SHA256": "0" * 64,
            "AK_FACTS_ROOT": str(root),
            "AK_FACTS_MEMBERS": str(members),
            "AK_FACTS_REGISTRY": str(registry),
        },
        capture_output=True,
        text=True,
        timeout=15,
    )
    if fail_registry:
        assert compiled.returncode != 0
        assert "cannot write" in compiled.stderr
        assert not list(facts.glob("*.jsonl"))
        return [], []
    assert compiled.returncode == 0, compiled.stderr
    [receipt] = facts.glob("*.jsonl")
    rows = [json.loads(line) for line in receipt.read_text().splitlines()]
    names = next(row["v"] for row in rows if row["k"] == "str")
    return rows, names


def test_registry_write_failure_makes_no_receipt(tmp_path: Path, release_core: Path) -> None:
    _receipt(tmp_path, release_core, "pub fn f() {}", fail_registry=True)


def test_variant_and_lexical_macro_bindings(tmp_path: Path, release_core: Path) -> None:
    rows, names = _receipt(tmp_path, release_core, SOURCE)
    bindings = {
        (names[row["key"]], names[name], names[identity])
        for row in rows
        if row["k"] == "door_bindings"
        for name, identity, _exposed, _original, _reexport, _publication in row["bindings"]
    }
    variant_line = SOURCE.splitlines().index("        use Alias::{Unit, Tuple, Record};") + 1
    variants = [
        row["site"]
        for row in rows
        if row["k"] == "door_site"
        and row["line"] == variant_line
        and row["site"]
        and row["site"][0] == 0
    ]
    assert variants
    assert all(
        names[site[1]].endswith("::facade")
        and names[site[3]] == "Public"
        and (names[site[2]], names[site[3]], names[site[4]]) in bindings
        for site in variants
    )
    assert {names[site[7]] for site in variants if len(site) == 8} == {"Unit", "Tuple", "Record"}
    macro_line = SOURCE.splitlines().index("        let _ = lexical!();") + 1
    macros = [
        row["site"]
        for row in rows
        if row["k"] == "door_site"
        and row["line"] == macro_line
        and row["site"]
        and row["site"][0] == 1
    ]
    assert macros
    assert all(
        names[site[1]].endswith("::macros")
        and names[site[3]] == "lexical"
        and (names[site[2]], names[site[3]], names[site[4]]) in bindings
        for site in macros
    )
    assert all(name != "block" for _, name, _ in bindings)


def test_the_driver_lists_each_expansion_of_the_pinned_compiler(
    tmp_path: Path, release_core: Path
) -> None:
    """rustc 1.100.0 (`tools/rustc-facts/rust-toolchain.toml`) gives no count of its expansions.

    The driver makes a new one and takes its index as the end of the list. If a later compiler
    changes this order, a lost call reads `not_built`, and that would count as read.
    """
    text = """#![doc = concat!("a", "b")]
macro_rules! two { () => { (stringify!(x), vec![1u8]) }; }
macro_rules! item { () => { pub fn made() -> usize { line!() as usize } }; }
item!();
pub mod inner { pub fn run() { let _ = (two!(), two!()); assert!(true); } }
pub fn last() -> String { format!("{}", 1) }
"""
    rows, _ = _receipt(tmp_path, release_core, text)
    calls = [row for row in rows if row["k"] == "macro_call"]
    written = {(row["line"], row["col"]) for row in calls}
    lines = text.splitlines()
    names_at = sorted(lines[line - 1][column:].split("!")[0] for line, column in written)
    assert names_at == sorted(
        ["concat", "stringify", "vec", "line", "item", "two", "two", "assert", "format"]
    )
    assert len(calls) == len(written)
    assert not [row for row in calls if {"not_built", "unread"} & set(row["found"])], calls


def test_generated_enum_import_does_not_create_an_authored_route(
    tmp_path: Path, release_core: Path
) -> None:
    macro = """
extern crate proc_macro;
use proc_macro::{Delimiter, Group, TokenStream, TokenTree};
#[proc_macro]
pub fn generate(input: TokenStream) -> TokenStream {
    let mut body: TokenStream = "use crate::facade::Choice; pub fn run()".parse().unwrap();
    body.extend([TokenTree::Group(Group::new(Delimiter::Brace, input))]);
    let mut outer: TokenStream = "mod generated".parse().unwrap();
    outer.extend([TokenTree::Group(Group::new(Delimiter::Brace, body))]);
    outer
}
"""
    source = """
mod provider { pub enum Choice { First } }
mod facade { pub(crate) use crate::provider::Choice; }
proc_hidden::generate!(use Choice::First; let _ = First;);
"""
    rows, names = _receipt(tmp_path, release_core, source, macro)
    line = (
        source.splitlines().index("proc_hidden::generate!(use Choice::First; let _ = First;);") + 1
    )
    sites = [row for row in rows if row["k"] == "door_site" and row["line"] == line]
    bound = [row["site"] for row in sites if row["site"] is not None]
    # The macro body writes `use crate::facade::Choice`: the call is the site of that use.
    assert sorted((site[0], names[site[1]]) for site in bound) == [
        (0, "probe::facade"),
        (3, "proc_hidden"),
    ]
    gaps = [row for row in sites if row["site"] is None]
    assert gaps and all(row["cause"] == "unresolved_binding" for row in gaps)
