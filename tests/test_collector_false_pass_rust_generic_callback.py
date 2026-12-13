# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Generic callback doors come from the source that names the target."""

import subprocess

import pytest
from core_support import runtime_status
from rust_repository import repository, rule, validate
from rust_resolved_support import _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize(
    "caller",
    [
        "pub fn run() { crate::a::apply(|| crate::c::target()); }\n",
        "pub fn run() { crate::a::apply(crate::c::target); }\n",
        "",
    ],
    ids=["closure", "function-item", "open-callee"],
)
def test_generic_callback_doors_start_where_the_target_is_written(
    tmp_path, release_core, monkeypatch, caller
):
    use_worker_facts_cache(tmp_path, monkeypatch)
    rules = tuple(
        rule(
            f"NO-{source.upper()}-TO-{target.upper()}",
            "forbidden_dependency",
            source=f"native.app.{source}",
            target=f"native.app.{target}",
            include_type_checking=True,
        )
        for source, target in [("a", "b"), ("a", "c"), ("b", "a"), ("b", "c")]
    )
    cycles = rule("MODULE-CYCLES", "no_component_cycles", level="module")
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\n",
            "crates/app/src/a.rs": "pub fn apply<F: Fn()>(f: F) { f(); }\n",
            "crates/app/src/b.rs": caller,
            "crates/app/src/c.rs": "pub fn target() {}\n",
        },
        rules=(*rules, cycles),
    )
    subprocess.run(
        ["cargo", "check", "--locked", "--offline"],
        cwd=root / "crates",
        check=True,
        capture_output=True,
    )
    frame = validate(root)["frame"]
    # The caller writes the target. An open callback still holds execution rules.
    assert frame["rules"]["MODULE-CYCLES"][1] == "PASS", frame["rules"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert runtime_status(frame, "MODULE-CYCLES") == "FAIL"
    expected = "UNKNOWN"
    assert runtime_status(frame, "NO-A-TO-B") == expected, frame["rules"]
    assert runtime_status(frame, "NO-A-TO-C") == expected, frame["rules"]
    for identifier in ("NO-B-TO-A", "NO-B-TO-C"):
        assert runtime_status(frame, identifier) == ("FAIL" if caller else "PASS"), frame["rules"]
        if caller:
            assert {
                frame["locations"][key]["path"]
                for row in frame["details"][identifier]
                for key in row["evidence"]
            } == {"crates/app/src/b.rs"}


@pytest.mark.parametrize(
    ("reverse_cfg", "has_cycle"),
    [("debug_assertions", False), ("not(debug_assertions)", True)],
    ids=["split-profiles", "one-release-profile"],
)
def test_written_callback_cycles_use_one_build(
    tmp_path, release_core, monkeypatch, reverse_cfg, has_cycle
):
    use_worker_facts_cache(tmp_path, monkeypatch)
    files = _sources(
        "pub fn invoke<F: Fn()>(callback: F) { callback(); }\npub fn independent() {}\n"
    )
    files["crates/app/src/a.rs"] += (
        "\n#[cfg(not(debug_assertions))]\npub fn run() { invoke(crate::b::target); }\n"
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
    )
    frame = validate(root)["frame"]
    assert runtime_status(frame, edge["id"]) == "FAIL", frame
    assert frame["rules"][cycles["id"]][1] == ("FAIL" if has_cycle else "UNKNOWN"), frame
    if not has_cycle:
        assert {
            row["written_cause"]
            for page in frame["explain"]["audit"]["pages"]
            for row in page
            if row["rule"] == cycles["id"] and row.get("written_cause")
        } == {"outside_configuration"}
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
