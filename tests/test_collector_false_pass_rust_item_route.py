# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A renamed import with no first route hop leaves the symbol rule undecided (#2283)."""

import json
import shutil
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import CRATE_RULES, component, report, repository, rule, statuses
from test_cli_native_rust_interface import _rustc_accepts

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

BRIDGE = "pub use crate::defs::secret as alias;\n"
RULES = (
    *CRATE_RULES,
    rule(
        "NO-SECRET",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        target_symbol="secret",
        include_type_checking=True,
    ),
    rule("INTERFACE", "interface_boundary"),
    rule("USED", "unused_public", source="native.base_crate.defs"),
)


@pytest.mark.parametrize(
    ("form", "expected"),
    [
        ("file", ("FAIL", "PASS", "PASS")),
        ("inline", ("UNKNOWN", "UNKNOWN", "UNKNOWN")),
        ("whole", ("PASS", "PASS", "FAIL")),
    ],
)
def test_a_crossing_needs_the_route_of_the_item_it_names(
    release_core: Path, tmp_path: Path, form: str, expected: tuple[str, str, str]
) -> None:
    files = {
        "crates/base/src/lib.rs": "pub mod defs;\npub mod bridge;\n",
        "crates/base/src/bridge.rs": BRIDGE,
        "crates/base/src/defs.rs": "pub fn secret() {}\n",
        "crates/app/src/lib.rs": "use base_crate::bridge::alias as _;\n",
    }
    if form == "inline":
        files["crates/base/src/lib.rs"] = f"pub mod defs;\npub mod bridge {{\n{BRIDGE}}}\n"
        del files["crates/base/src/bridge.rs"]
    if form == "whole":
        files["crates/app/src/lib.rs"] = "use base_crate::bridge as _;\n"
    parts = (
        {**component("base", "base_crate"), "public": ["native.base_crate.defs:secret"]},
        component("app", "app", ("base",)),
    )
    root = repository(tmp_path, release_core, files, parts, RULES, type_reach=False)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.16.0"
    path.write_text(json.dumps(contract))
    commit_tree(root)
    _rustc_accepts(root)

    result = report(root)
    rows = statuses(result)
    assert tuple(rows[name] for name in ("NO-SECRET", "INTERFACE", "USED")) == expected
    if form == "inline":
        frame = result["frame"]
        for name in ("NO-SECRET", "INTERFACE", "USED"):
            assert "uncertain_hop native.base_crate.bridge.alias" in frame["explained"][name]
        held = frame["explain"]["holds"]["rules"]["INTERFACE"]["interface"]["imports"][0]
        assert held["cause"] == {
            "kind": "uncertain_hop",
            "at": "native.base_crate.bridge.alias",
        }
        assert any(
            frame["locations"][evidence] == {"path": "crates/app/src/lib.rs", "line": 1}
            for evidence in held["evidence"]
        )
