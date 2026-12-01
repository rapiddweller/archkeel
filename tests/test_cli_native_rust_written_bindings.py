# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler receipts keep variant routes and lexical macro bindings."""

import json
import os
import subprocess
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


def test_variant_and_lexical_macro_bindings(tmp_path: Path, release_core: Path) -> None:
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
    source.write_text(SOURCE)
    facts, registry = root / "facts", root / "registry"
    facts.mkdir()
    registry.mkdir()
    members = root / "members.tsv"
    members.write_text(f"{root.as_posix()}\t{source.as_posix()}\tother\n")
    lib = rustc.parent.parent / "lib"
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
    assert compiled.returncode == 0, compiled.stderr
    [receipt] = facts.glob("*.jsonl")
    rows = [json.loads(line) for line in receipt.read_text().splitlines()]
    names = next(row["v"] for row in rows if row["k"] == "str")
    bindings = {
        (names[row["key"]], names[name], names[identity])
        for row in rows
        if row["k"] == "door_bindings"
        for name, identity, _ in row["bindings"]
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
