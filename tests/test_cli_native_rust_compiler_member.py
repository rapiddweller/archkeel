# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2100: the compiler binds a path call to one specialized inherent declaration."""

from pathlib import Path

import pytest
from rust_repository import APP, repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev
from test_cli_native_rust_interface import _rustc_accepts

pytestmark = needs_rustc_dev

BASE = {
    "crates/base/src/lib.rs": "mod a;\nmod b;\nmod record;\npub use record::{A, B, Record};\n",
    "crates/base/src/record.rs": "pub struct A;\npub struct B;\npub struct Record<T>(pub T);\n",
    "crates/base/src/a.rs": (
        "use crate::record::{A, Record};\nimpl Record<A> { pub fn receipt() -> u8 { 1 } }\n"
    ),
    "crates/base/src/b.rs": (
        "use crate::record::{B, Record};\nimpl Record<B> { pub fn receipt() -> u8 { 2 } }\n"
    ),
}
USERS = rule("USER", "unused_public", source="native", item_kinds=["function"])


@pytest.mark.parametrize(
    ("argument", "target", "call_prefix", "declaration_prefix"),
    [
        ("A", "a", "", ""),
        ("B", "b", "", ""),
        pytest.param("A", "a", 'let _ = "é"; ', "", id="unicode-call"),
        pytest.param("B", "b", "", "/* é */ ", id="unicode-declaration"),
    ],
)
def test_same_named_specializations_have_different_targets(
    release_core: Path,
    tmp_path: Path,
    argument: str,
    target: str,
    call_prefix: str,
    declaration_prefix: str,
) -> None:
    declaration_file = f"crates/base/src/{target}.rs"
    files = {
        **BASE,
        declaration_file: BASE[declaration_file].replace("pub fn", f"{declaration_prefix}pub fn"),
        "crates/app/src/lib.rs": (
            f"use base_crate::{{{argument}, Record}};\n"
            f"pub(crate) fn receipt() -> u8 {{ {call_prefix}Record::<{argument}>::receipt() }}\n"
        ),
    }
    forbid = rule(
        "ACTUAL",
        "forbidden_dependency",
        source="native.app",
        target=f"native.base_crate.{target}",
        target_symbol="Record",
        include_type_checking=True,
    )
    root = repository(tmp_path, release_core, files, rules=(USERS, forbid), type_reach=True)
    _rustc_accepts(root)
    found = validate(root)
    assert "refusal" not in found, found
    assert statuses(found)["USER"] == "PASS", found["frame"]["explained"]
    assert statuses(found)["ACTUAL"] == "FAIL", found["frame"]["details"]
    assert any(
        hit["target"] == f"native.base_crate.{target}"
        for hit in found["frame"]["details"]["ACTUAL"]
    )


@pytest.mark.parametrize(
    ("extra_function", "want"), [("", "PASS"), ("pub fn receipt() {}\n", "FAIL")]
)
def test_an_inferred_specialization_does_not_use_a_same_named_free_function(
    release_core: Path, tmp_path: Path, extra_function: str, want: str
) -> None:
    files = {
        **BASE,
        "crates/base/src/a.rs": BASE["crates/base/src/a.rs"] + extra_function,
        "crates/base/src/b.rs": "",
        "crates/app/src/lib.rs": (
            "use base_crate::Record;\npub(crate) fn read() -> u8 { Record::receipt() }\n"
        ),
    }
    root = repository(tmp_path, release_core, files, rules=(USERS,), type_reach=True)
    _rustc_accepts(root)
    found = validate(root)
    assert statuses(found)["USER"] == want, found["frame"]["explained"]
    if extra_function:
        assert found["frame"]["details"]["USER"][0]["target"] == "native.base_crate.a:receipt"


@pytest.mark.parametrize(
    ("unrelated", "caller_type", "unused_function"),
    [
        pytest.param("pub fn Record() {}", "use base_crate::Record;", True, id="value"),
        pytest.param("pub struct Record {}", "use base_crate::Record;", False, id="type"),
        pytest.param(
            "pub type Record = u64;",
            "type Record = base_crate::Record<base_crate::A>;",
            False,
            id="alias",
        ),
        pytest.param(
            "pub use crate::helper as Record;",
            "use base_crate::Record;",
            False,
            id="macro",
        ),
    ],
)
def test_a_member_call_does_not_name_an_unrelated_item_in_the_impl_module(
    release_core: Path,
    tmp_path: Path,
    unrelated: str,
    caller_type: str,
    unused_function: bool,
) -> None:
    files = {
        **BASE,
        "crates/base/src/lib.rs": BASE["crates/base/src/lib.rs"]
        + "#[macro_export]\nmacro_rules! helper { () => {} }\n",
        "crates/base/src/a.rs": (
            "impl crate::record::Record<crate::record::A> { pub fn receipt() -> u8 { 1 } }\n"
            f"{unrelated}\n"
        ),
        "crates/base/src/b.rs": "",
        "crates/app/src/lib.rs": (
            f"{caller_type}\npub(crate) fn read() -> u8 {{ Record::receipt() }}\n"
        ),
    }
    dependency = {
        "source": "native.app",
        "target": "native.base_crate.a",
        "include_type_checking": True,
    }
    physical = rule("PHYSICAL", "forbidden_dependency", **dependency)
    symbol = rule("SYMBOL", "forbidden_dependency", target_symbol="Record", **dependency)
    root = repository(
        tmp_path, release_core, files, rules=(USERS, physical, symbol), type_reach=True
    )
    _rustc_accepts(root)
    found = validate(root)
    assert statuses(found)["PHYSICAL"] == "FAIL", found["frame"]["explained"]
    if unused_function:
        assert statuses(found)["USER"] == "FAIL", found["frame"]["explained"]
        assert found["frame"]["details"]["USER"][0]["target"] == "native.base_crate.a:Record"
    assert statuses(found)["SYMBOL"] == "UNKNOWN", found["frame"]["explained"]


def test_an_associated_call_without_compiler_facts_stays_held(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "crates/base/src/b.rs": "",
        "crates/app/src/lib.rs": (
            "use base_crate::Record;\npub(crate) fn read() -> u8 { Record::receipt() }\n"
        ),
    }
    root = repository(
        tmp_path, release_core, files, rules=(USERS,), declared=True, type_reach=False
    )
    _rustc_accepts(root)
    found = validate(root)
    assert statuses(found)["USER"] == "UNKNOWN"
    hold = found["frame"]["explain"]["holds"]["rules"]["USER"]
    assert hold["pairs"] == [{"source": "native.app", "target": "native.base_crate.a"}]


def test_a_verified_build_without_the_call_cannot_prove_the_declaration(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "crates/app/Cargo.toml": APP + "\n[features]\nread-receipt = []\n",
        "crates/base/src/b.rs": "",
        "crates/app/src/lib.rs": (
            "use base_crate::Record;\n"
            '#[cfg(feature = "read-receipt")]\n'
            "pub(crate) fn read() -> u8 { Record::receipt() }\n"
        ),
    }
    root = repository(tmp_path, release_core, files, rules=(USERS,), type_reach=True)
    _rustc_accepts(root)
    found = validate(root)
    assert statuses(found)["USER"] == "UNKNOWN", found["frame"]["explained"]
    hold = found["frame"]["explain"]["holds"]["rules"]["USER"]
    assert hold["pairs"] == [{"source": "native.app", "target": "native.base_crate.a"}]
