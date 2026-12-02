# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A generic callback is a compiler-resolved door or a scoped gap."""

import subprocess

import pytest
from core_support import runtime_status
from rust_repository import repository, rule, validate
from rust_resolved_support import _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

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


@pytest.mark.parametrize(
    ("reverse_cfg", "has_cycle"),
    [("debug_assertions", False), ("not(debug_assertions)", True)],
    ids=["split-profiles", "one-release-profile"],
)
def test_linked_callback_cycles_use_one_build(
    tmp_path, release_core, monkeypatch, reverse_cfg, has_cycle
):
    use_worker_facts_cache(tmp_path, monkeypatch)
    files = _sources(
        "pub fn invoke<F: Fn()>(callback: F) { callback(); }\npub fn independent() {}\n"
    )
    files["crates/app/src/lib.rs"] += (
        "\n#[cfg(not(debug_assertions))]\npub fn run() { a::invoke(b::target); }\n"
    )
    files["crates/app/src/b.rs"] += (
        f"\npub fn target() {{}}\n#[cfg({reverse_cfg})]\n"
        "pub fn reverse() { crate::a::independent(); }\n"
    )
    cycles = rule("MODULE-CYCLES", "no_component_cycles", level="module")
    edge = rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        source="native.app.a",
        target="native.app.b",
        include_type_checking=True,
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        components=_parts(),
        rules=(cycles, edge),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert runtime_status(frame, edge["id"]) == "FAIL", frame
    status = runtime_status(frame, cycles["id"])
    assert (status == "FAIL") == has_cycle, frame
