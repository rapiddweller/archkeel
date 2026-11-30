# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The compiler must finish when a call normalizes nested opaque iterators."""

import json
import os
import subprocess
import tomllib
from pathlib import Path

from core_support import SUFFIX
from rustc_dev_support import DRIVER_TOOLCHAIN, needs_rustc_dev

pytestmark = needs_rustc_dev

SOURCE = """
pub struct Module(u32);
pub struct Table(Vec<(u32, Module)>);

pub fn first(table: &Table) -> Option<&Module> {
    table.module_rows().next()
}

impl Table {
    pub fn module_rows(&self) -> impl Iterator<Item = &Module> + '_ {
        self.iter().map(|(_, row)| row)
    }

    fn iter(&self) -> impl Iterator<Item = &(u32, Module)> {
        self.0.iter()
    }
}
"""


def test_nested_opaque_iterators_emit_call_and_type_facts(
    tmp_path: Path, release_core: Path
) -> None:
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
    lib = rustc.parent.parent / "lib"
    source = root / "lib.rs"
    source.write_text(SOURCE)
    facts, registry = root / "facts", root / "registry"
    facts.mkdir()
    registry.mkdir()
    members = root / "members.tsv"
    members.write_text(f"{root.as_posix()}\t{source.as_posix()}\tother\n")
    compiled = subprocess.run(
        [driver, rustc, "--crate-name", "probe", "--crate-type", "lib", "--emit=metadata", source],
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
    _, table, *records = map(json.loads, receipt.read_text().splitlines())
    names = table["v"]
    assert any(
        row["k"] == "call" and names[row["callee"]].endswith("::module_rows") for row in records
    )
    hidden = {
        names[row["d"]]: [names[nested] for nested in row["opaque"]]
        for row in records
        if row["k"] == "opaque"
    }
    [outer] = [name for name in hidden if "::module_rows::" in name]
    [inner] = [name for name in hidden if "::iter::" in name]
    assert inner in hidden[outer]
