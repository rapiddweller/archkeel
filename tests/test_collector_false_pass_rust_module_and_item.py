# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rustc distinguishes the module `reply` from a function of the same name (AD-2260)."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from rust_repository import component, repository, rule, statuses, validate
from test_cli_native_rust_interface import _rustc_accepts

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

WRITTEN = "pub mod reply;\npub fn reply() {}\n"
GLOBBED = "pub mod reply;\nmod other;\npub use other::*;\n"
ALONE = "pub mod reply;\n"
USE_FN = "use base_crate::reply;\npub fn f() {\n    reply();\n}\n"
PATH_FN = "pub fn f() {\n    base_crate::reply();\n}\n"
INTO_MODULE = "pub fn f() {\n    base_crate::reply::inner();\n}\n"
USE_MODULE = "use base_crate::reply;\npub fn f() {\n    reply::inner();\n}\n"
# (name, root of base, app, status of both rules)
PLANTS = [
    ("use of the function beside a module", WRITTEN, USE_FN, "FAIL"),
    ("path to the function beside a module", WRITTEN, PATH_FN, "FAIL"),
    ("path to a globbed function beside a module", GLOBBED, PATH_FN, "FAIL"),
    ("path into the module", WRITTEN, INTO_MODULE, "PASS"),
    ("use of a module without a same-named item", ALONE, USE_MODULE, "PASS"),
]
RULES = (
    rule(
        "NO-REPLY-FN",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        target_symbol="reply",
        include_type_checking=True,
    ),
    rule("BOUNDARY", "interface_boundary"),
)


@pytest.mark.parametrize(("name", "base", "app", "status"), PLANTS, ids=[p[0] for p in PLANTS])
def test_a_path_that_ends_at_a_module_never_hides_the_item_of_its_name(
    core_binary: Path, tmp_path: Path, name: str, base: str, app: str, status: str
) -> None:
    files = {
        "crates/base/src/lib.rs": base,
        "crates/base/src/reply.rs": "pub fn inner() {}\n",
        "crates/app/src/lib.rs": app,
    }
    if "mod other;" in base:
        files["crates/base/src/other.rs"] = "pub fn reply() {}\n"
    # The interface lists the function `inner` of the module: the function `reply` is not public.
    owner = {**component("base", "base_crate"), "public": ["native.base_crate.reply:inner"]}
    repository(
        tmp_path,
        core_binary,
        files,
        (owner, component("app", "app", ("base",))),
        RULES,
    )
    _rustc_accepts(tmp_path)
    result = validate(tmp_path)
    found = statuses(result)
    # AD-1048: no function `reply` exists in `base`, so the symbol rule examined nothing.
    symbol = "UNKNOWN" if name.startswith("use of a module without") else status
    if name == "path into the module":
        # `app` calls only `base_crate::reply::inner()` (allowed), while `base/src/lib.rs` defines
        # an undeclared crate-root `pub fn reply()` (AD-608 / CE1 crate-root publication).
        assert found["NO-REPLY-FN"] == "PASS", name
        assert found["BOUNDARY"] == "FAIL", name
        boundary_rows = result["frame"]["details"]["BOUNDARY"]
        assert all(row["source"] != "native.app" for row in boundary_rows), boundary_rows
        assert {(row["target"], row["cause"]) for row in boundary_rows} == {
            ("native.base_crate:reply", "publication outside the public interface")
        }
        return
    assert (found["NO-REPLY-FN"], found["BOUNDARY"]) == (symbol, status), name
