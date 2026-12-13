# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2190: a generic call keeps the bindings written by its caller."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

import pytest
from rust_repository import component, repository, rule, statuses, validate
from rustc_dev_support import use_worker_facts_cache

NO_B_TO_C = rule(
    "NO-B-TO-C",
    "forbidden_dependency",
    source="native.app.b",
    target="native.app.c",
    include_type_checking=True,
)
COMPONENTS = (
    component("base", "base_crate"),
    component("caller", "app.b"),
    component("callee", "app.a"),
    component("implementation", "app.c"),
    component("facade", "app.d"),
)
IMPL = (
    "impl std::fmt::Display for S { "
    "fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result "
    '{ f.write_str("implementation") } }\n'
)


def cargo(root: Path, target: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["cargo", "check", "--offline", "--manifest-path", str(root / "crates/Cargo.toml")],
        env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        capture_output=True,
        text=True,
        check=False,
    )


@pytest.mark.parametrize("form", ["generic", "dyn", "reexport", "direct", "named-type"])
def test_a_generic_call_keeps_its_written_provider(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, form: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    dynamic = form == "dyn"
    callee = (
        "use std::fmt::{Display, Formatter, Result};\n"
        "struct Format<'a>(&'a dyn Display);\n"
        "impl Display for Format<'_> {\n"
        "    fn fmt(&self, out: &mut Formatter<'_>) -> Result { self.0.fmt(out) }\n"
        "}\n"
        "pub fn apply(x: Box<dyn Display>) -> String { Format(&*x).to_string() }\n"
        if dynamic
        else "pub fn apply<T: std::fmt::Display>(x: T) -> String { x.to_string() }\n"
    )
    result_type = "Box<dyn std::fmt::Display>" if dynamic else "crate::c::S"
    value = "Box::new(S)" if dynamic else "S"
    implementation = f"pub struct S;\n{IMPL}pub fn make() -> {result_type} {{ {value} }}\n"
    facade = (
        "pub use crate::c::make;\n"
        if form == "reexport"
        else f"pub fn make() -> {result_type} {{ crate::c::make() }}\n"
    )
    producer = "crate::c::make()" if form == "direct" else "crate::d::make()"
    apply = "crate::a::apply::<crate::c::S>" if form == "named-type" else "crate::a::apply"
    files = {
        "crates/app/src/lib.rs": "mod a;\nmod b;\nmod c;\nmod d;\n",
        "crates/app/src/a.rs": callee,
        "crates/app/src/b.rs": f"pub fn run() -> String {{ {apply}({producer}) }}\n",
        "crates/app/src/c.rs": implementation,
        "crates/app/src/d.rs": facade,
    }
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=COMPONENTS,
        rules=(NO_B_TO_C,),
    )
    compiled = cargo(root, tmp_path / "target")
    assert compiled.returncode == 0, compiled.stderr
    result = validate(root)
    # The door row alone (AD-2260 rule 9): the unapproved window of the `dyn` form is its own
    # finding below (`WINDOWS-ACCEPTED`), and the runtime fold would read it into the door row.
    verdict = statuses(result)["NO-B-TO-C"]
    assert verdict == ("FAIL" if form in {"direct", "named-type"} else "PASS"), result
    if dynamic:
        inventory = result["frame"]["rust_indirect_calls"]
        # The coercion in `c` knows S. The virtual call in `a` has an erased receiver.
        # The module `c` has its own directory: the old path (`c.rs`) would make this vacuous.
        assert (root / "crates/app/src/c/mod.rs").is_file()
        assert not any(
            row["site"]["file"] == "crates/app/src/c/mod.rs" for row in inventory["windows"]
        )
        assert any(
            row["site"]["file"] == "crates/app/src/a/mod.rs"
            and row["site"]["line"] == 4
            and "virtual" in row["kinds"]
            for row in inventory["windows"]
        ), inventory
        assert result["frame"]["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", result["frame"]["rules"]
        assert result["frame"]["status"] not in {"PASS", "CONDITIONAL_PASS"}, result["frame"]

    with (root / "crates/app/src/lib.rs").open("a") as source:
        source.write('#[test] fn dispatches() { assert_eq!(b::run(), "implementation"); }\n')
    executed = subprocess.run(
        ["cargo", "test", "--offline", "--manifest-path", str(root / "crates/Cargo.toml")],
        env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "target")},
        capture_output=True,
        text=True,
        check=False,
    )
    assert executed.returncode == 0, executed.stderr

    (root / "crates/app/src/c.rs").write_text(implementation.replace(IMPL, ""))
    mutation = cargo(root, tmp_path / "target")
    assert mutation.returncode != 0, mutation.stderr


def test_generic_callee_does_not_get_its_callers_private_impl(
    tmp_path: Path, release_core: Path
) -> None:
    no_a_to_b = rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        source="native.app.a",
        target="native.app.b",
        include_type_checking=True,
    )
    files = {
        "crates/app/src/lib.rs": "mod a;\nmod b;\n",
        "crates/app/src/a.rs": "pub fn make<T: Default>() -> T { T::default() }\n",
        "crates/app/src/b.rs": (
            "#[derive(Default)] struct Hidden;\n"
            "pub fn trigger() { let _: Hidden = crate::a::make(); }\n"
        ),
    }
    root = repository(tmp_path / "repo", release_core, files, rules=(no_a_to_b,))
    compiled = cargo(root, tmp_path / "target")
    assert compiled.returncode == 0, compiled.stderr
    result = validate(root)
    assert statuses(result)["NO-A-TO-B"] == "PASS", result


def test_a_cross_crate_reexport_belongs_to_the_facade(tmp_path: Path, release_core: Path) -> None:
    no_caller_to_impl = rule(
        "NO-B-TO-BASE-C",
        "forbidden_dependency",
        source="native.app.b",
        target="native.base_crate.c",
        include_type_checking=True,
    )
    no_facade_to_impl = rule(
        "NO-D-TO-BASE-C",
        "forbidden_dependency",
        source="native.app.d",
        target="native.base_crate.c",
        include_type_checking=True,
    )
    implementation = f"pub struct S;\n{IMPL}pub fn make() -> S {{ S }}\n"
    files = {
        "crates/base/src/lib.rs": "pub mod c;\n",
        "crates/base/src/c.rs": implementation,
        "crates/app/src/lib.rs": "mod a;\nmod b;\nmod d;\n",
        "crates/app/src/a.rs": (
            "pub fn apply<T: std::fmt::Display>(x: T) -> String { x.to_string() }\n"
        ),
        "crates/app/src/b.rs": "pub fn run() -> String { crate::a::apply(crate::d::make()) }\n",
        "crates/app/src/d.rs": "pub use base_crate::c::make;\n",
    }
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=COMPONENTS,
        rules=(no_caller_to_impl, no_facade_to_impl),
    )
    compiled = cargo(root, tmp_path / "target")
    assert compiled.returncode == 0, compiled.stderr
    result = validate(root)
    verdicts = statuses(result)
    assert verdicts["NO-B-TO-BASE-C"] == "PASS", result
    assert verdicts["NO-D-TO-BASE-C"] == "FAIL", result
    with (root / "crates/app/src/lib.rs").open("a") as source:
        source.write('#[test] fn dispatches() { assert_eq!(b::run(), "implementation"); }\n')
    executed = subprocess.run(
        ["cargo", "test", "--offline", "--manifest-path", str(root / "crates/Cargo.toml")],
        env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "target")},
        capture_output=True,
        text=True,
        check=False,
    )
    assert executed.returncode == 0, executed.stderr
    (root / "crates/base/src/c.rs").write_text(implementation.replace(IMPL, ""))
    mutation = cargo(root, tmp_path / "target")
    assert mutation.returncode != 0, mutation.stderr
