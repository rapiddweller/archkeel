# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3201: a compiler-bound re-export cannot hide a forbidden symbol."""

import json
from pathlib import Path

import pytest
from core_support import runtime_statuses
from corpus_support import commit_tree
from rust_repository import component, outcome, repository, rule
from rustc_dev_support import needs_rustc_dev
from test_cli_native_rust_interface import _rustc_accepts
from test_collector_false_pass_rust_unread_macro import PLANTS, D, _files

pytestmark = needs_rustc_dev

BASE = "mod vocab;\npub use vocab::Profile as Lang;\npub fn make() {}\n"
VOCAB = "pub enum Profile { Rust }\n"
ALIAS = "pub fn f(_: base_crate::Lang) {}\n"


@pytest.mark.parametrize(
    ("source", "allow_build", "expected"),
    [
        (ALIAS, True, "FAIL"),
        (ALIAS, False, "REFUSED"),
        ('#[cfg(feature = "hidden")]\n' + ALIAS, True, "UNKNOWN"),
        ("pub fn f() { base_crate::make(); }\n", True, "PASS"),
    ],
    ids=["alias", "no-compiler", "unbuilt-alias", "no-use"],
)
def test_target_symbol_needs_compiler_binding(
    release_core: Path, tmp_path: Path, source: str, allow_build: bool, expected: str
) -> None:
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    rules = tuple(
        rule(
            name,
            "forbidden_dependency",
            source="native.app",
            target="native",
            target_symbol="Profile",
            include_type_checking=True,
            **options,
        )
        for name, options in (("NO-PROFILE", {}), ("SOURCE-NAMES", {"source_symbol_only": True}))
    )
    repository(
        tmp_path,
        release_core,
        {
            "crates/base/src/lib.rs": BASE,
            "crates/base/src/vocab.rs": VOCAB,
            "crates/app/src/lib.rs": source,
        },
        parts,
        rules,
        type_reach=False,
    )
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.19.0"
    path.write_text(json.dumps(contract))
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    code, result = outcome(tmp_path, allow_build=allow_build)
    if expected == "REFUSED":
        # AD-3426: no permission to build gives UNKNOWN with its cause, never a PASS.
        assert code == 2
        assert result["status"] == "UNKNOWN"
        assert runtime_statuses(result)["NO-PROFILE"] == "UNKNOWN"
        assert any(
            "operator_not_allowed" in hold["reason"]
            for hold in result["frame"]["rule_holds"]["NO-PROFILE"]
        )
        return
    statuses = runtime_statuses(result)
    assert statuses["NO-PROFILE"] == expected, result
    assert statuses["SOURCE-NAMES"] == expected, result
    assert result["frame"]["status"] == expected, result
    if expected == "PASS":
        [coverage] = result["frame"]["coverage"]
        assert coverage["states"]["source"] == "complete"
        assert coverage["source_observations"]["compiler_indirect_calls"]["complete"]
        assert not result["frame"]["collection_gaps"]


def test_target_symbol_in_definition_module(release_core: Path, tmp_path: Path) -> None:
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    forbidden = rule(
        "NO-PROFILE",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate.vocab",
        target_symbol="Profile",
        include_type_checking=True,
    )
    repository(
        tmp_path,
        release_core,
        {
            "crates/base/src/lib.rs": BASE,
            "crates/base/src/vocab.rs": VOCAB,
            "crates/app/src/lib.rs": ALIAS,
        },
        parts,
        (forbidden,),
        type_reach=False,
    )
    _rustc_accepts(tmp_path)
    _, result = outcome(tmp_path)
    assert runtime_statuses(result)["NO-PROFILE"] == "FAIL", result


@pytest.mark.parametrize(
    "base",
    [
        "mod vocab; pub mod facade { pub use crate::vocab::Profile as Middle; } "
        "pub use facade::Middle as Lang;",
        "mod vocab; mod facade { pub use crate::vocab::Profile as Middle; } "
        "pub use facade::Middle as Lang;",
        "mod vocab; mod a { pub use crate::vocab::Profile as Middle; } "
        "mod b { pub use crate::a::Middle as Next; } pub use b::Next as Lang;",
        "mod vocab; mod a { pub use crate::vocab::Profile as Middle; } "
        "mod b { pub use crate::a::*; } pub use b::Middle as Lang;",
        "mod vocab; mod a { pub use crate::vocab::Profile as Middle; } "
        "mod b { pub use crate::a::Middle as Other; } pub use b::Other as Lang;",
    ],
    ids=["public", "private", "three", "glob", "renamed"],
)
def test_intermediate_reexport_never_passes(release_core: Path, tmp_path: Path, base: str) -> None:
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    rules = tuple(
        rule(
            name,
            "forbidden_dependency",
            source="native.app",
            target="native",
            target_symbol="Middle",
            include_type_checking=True,
            **options,
        )
        for name, options in (("NO-MIDDLE", {}), ("SOURCE-NAMES", {"source_symbol_only": True}))
    )
    rules += tuple(
        rule(
            identifier,
            "forbidden_dependency",
            source="native.app",
            target="native",
            target_symbol=symbol,
            include_type_checking=True,
        )
        for identifier, symbol in (
            ("NO-LANG", "Lang"),
            ("NO-PROFILE", "Profile"),
            ("NO-SAFE", "Safe"),
        )
    )
    repository(
        tmp_path,
        release_core,
        {
            "crates/base/src/lib.rs": base,
            "crates/base/src/vocab.rs": VOCAB + "pub struct Safe;\n",
            "crates/app/src/lib.rs": ALIAS,
        },
        parts,
        rules,
        type_reach=False,
    )
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.19.0"
    path.write_text(json.dumps(contract))
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    _, result = outcome(tmp_path)
    statuses = runtime_statuses(result)
    assert statuses["NO-MIDDLE"] in ("UNKNOWN", "FAIL"), result
    assert statuses["SOURCE-NAMES"] in ("UNKNOWN", "FAIL"), result
    assert statuses["NO-LANG"] == "FAIL", result
    assert statuses["NO-PROFILE"] == "FAIL", result
    assert statuses["NO-SAFE"] == "PASS", result
    assert result["frame"]["status"] != "PASS", result


def test_unmeasured_macro_expansion_keeps_its_hold(release_core: Path, tmp_path: Path) -> None:
    source, _, _ = PLANTS["a procedural macro in a fn body, by path"]
    forbidden = rule(
        "NO-F",
        "forbidden_dependency",
        source="native.app.a",
        target="native.app.d",
        target_symbol="f",
        include_type_checking=True,
    )
    repository(tmp_path, release_core, _files(source, D), rules=(forbidden,), type_reach=True)
    _rustc_accepts(tmp_path)
    _, result = outcome(tmp_path)
    assert runtime_statuses(result)["NO-F"] in ("UNKNOWN", "FAIL"), result
    assert result["frame"]["status"] != "PASS", result
    assert result["frame"]["collection_gaps"], result
    assert any(hold["gap_ids"] for hold in result["frame"]["rule_holds"]["NO-F"]), result
