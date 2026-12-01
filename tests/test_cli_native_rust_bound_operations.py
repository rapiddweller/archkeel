# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compiler-bound operations on opaque and generic values."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("source", "expected", "line"),
    [
        ("pub fn run() -> u32 { crate::b::opaque().run() }\n", "FAIL", 1),
        ("pub fn run<T: crate::d::Run>(x: &T) -> u32 {\n    x.run()\n}\n", "FAIL", 2),
        ("pub fn run<F: Fn() -> u32>(f: F) -> u32 { f() }\n", "PASS", None),
    ],
)
def test_bound_operation_names_the_authored_trait(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    expected: str,
    line: int | None,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    root = repository(
        tmp_path / "bound",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> impl crate::d::Run { crate::d::Value }\n",
            "crates/app/src/d.rs": (
                "pub trait Run { fn run(&self) -> u32; }\n"
                "pub struct Value;\n"
                "impl Run for Value { fn run(&self) -> u32 { 1 } }\n"
            ),
        },
        components=parts,
        rules=(CRATE_RULES[1],),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    if line is not None:
        assert any(
            frame["locations"][key]["path"] == "crates/app/src/a.rs"
            and frame["locations"][key]["line"] == line
            for row in frame["details"]["REQUIRES"]
            for key in row["evidence"]
        )
