# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A generic callback is a compiler-resolved door or a scoped gap."""

import subprocess

import pytest
from core_support import runtime_status
from rust_repository import repository, rule, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev


@pytest.mark.parametrize("bound", [True, False], ids=["known-callee", "open-callee"])
def test_generic_callback_does_not_hide_a_dependency(tmp_path, release_core, monkeypatch, bound):
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    no_callback = rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        source="native.app.a",
        target="native.app.b",
        include_type_checking=True,
    )
    run = "pub fn run() { a::invoke(b::target); }\n" if bound else ""
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\n" + run,
            "crates/app/src/a.rs": "pub fn invoke<F: Fn()>(callback: F) { callback(); }\n",
            "crates/app/src/b.rs": "pub fn target() {}\n",
        },
        rules=(no_callback,),
        type_reach=True,
    )
    subprocess.run(
        ["cargo", "check", "--locked", "--offline"],
        cwd=root / "crates",
        check=True,
        capture_output=True,
    )
    frame = validate(root)["frame"]
    assert runtime_status(frame, no_callback["id"]) == ("FAIL" if bound else "UNKNOWN"), frame
    if bound:
        assert any(
            frame["locations"][key]["path"] == "crates/app/src/a.rs"
            and frame["locations"][key]["line"] == 1
            for row in frame["details"][no_callback["id"]]
            for key in row["evidence"]
        ), frame
