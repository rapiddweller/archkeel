# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A selected method in a binary target can close a real cycle (AD-1790)."""

import json
import subprocess
from pathlib import Path

import pytest
from core_support import runtime_status
from rust_repository import APP, assert_open_pair, repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev


@needs_rustc_dev
def test_a_binary_cycle_needs_the_facts_of_the_binary(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "mod caller {}\nmod worker {}\n",
            "crates/app/src/main.rs": "mod caller;\nmod worker;\nfn main() { caller::run(); }\n",
            "crates/app/src/caller.rs": "pub struct Value;\npub fn run() { Value.touch(); }\n",
            "crates/app/src/worker.rs": (
                "use crate::caller::Value;\nimpl Value { pub fn touch(&self) {} }\n"
            ),
        },
        rules=(rule("CYCLE", "no_component_cycles", level="module"),),
        type_reach=True,
    )
    subprocess.run(
        [
            "cargo",
            "run",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--target-dir",
            str(tmp_path / "run"),
        ],
        cwd=root / "crates",
        check=True,
    )
    assert statuses(validate(root, allow_build=False))["CYCLE"] == "UNKNOWN"
    result = validate(root)
    assert statuses(result)["CYCLE"] == "FAIL", result["frame"]["explained"]


@needs_rustc_dev
def test_an_impl_with_only_inherited_methods_keeps_the_binary_pair(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cache = tmp_path / "facts"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/main.rs": (
                "mod caller;\nmod worker;\nmod types;\nfn main() { caller::run(); }\n"
            ),
            "crates/app/src/types.rs": (
                "pub struct Value;\npub struct Spare;\npub trait Listen { fn step(&self) {} }\n"
            ),
            "crates/app/src/caller.rs": (
                "use crate::types::{Listen, Value};\npub fn run() { Value.step(); }\n"
                "pub fn back() {}\n"
            ),
            "crates/app/src/worker.rs": (
                "use crate::caller::back;\nuse crate::types::{Listen, Spare};\n"
                "impl Listen for Spare { fn step(&self) { back(); } }\n"
                "mod hidden { use crate::types::{Listen, Value}; impl Listen for Value {} }\n"
            ),
        },
        rules=(rule("CYCLE", "no_component_cycles", level="module"),),
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["CYCLE"][1] == "UNKNOWN", frame["explained"]
    pair = next(
        pair
        for pair in frame["explain"]["holds"]["rules"]["CYCLE"]["pairs"]
        if pair["source"] == "native.app.bin_app.caller"
        and pair["target"] == "native.app.bin_app.worker"
    )
    assert pair["rust_dispatch"]["cause"] == "Reached"
    units = (
        [json.loads(line) for line in path.read_text().splitlines()]
        for path in cache.glob("work/*/default/raw/app-*.jsonl")
    )
    [unit] = [rows for rows in units if rows[0]["crate_types"] == ["bin"]]
    names = unit[1]["v"]
    hidden = names.index("crates/app/src/main.rs\0app::worker::hidden")
    records = [record for record in unit[2:] if record.get("m") == hidden]
    assert any(record["k"] == "impl" and record["run"] for record in records)
    assert not any(record["k"] == "mod" for record in records)
    [binding] = [record for record in records if record["k"] == "binary_module"]
    assert names[binding["file"]] == "crates/app/src/worker.rs"


@needs_rustc_dev
def test_a_generated_binary_body_keeps_the_caller_pair(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/main.rs": "mod a;\nmod b;\nmod types;\nfn main() { a::run(); }\n",
            "crates/app/src/types.rs": "use crate::b::Value;\npub fn make() -> Value { Value }\n",
            "crates/app/src/a.rs": (
                "macro_rules! make_hidden { () => {\n"
                "    mod hidden {\n"
                "        pub fn run() { drop(crate::types::make()); }\n"
                "    }\n"
                "} }\n"
                "make_hidden!();\n"
                "pub fn run() { hidden::run(); }\n"
            ),
            "crates/app/src/b.rs": (
                "pub struct Value;\n"
                'impl Drop for Value { fn drop(&mut self) { println!("reached b"); } }\n'
            ),
        },
        rules=(
            rule(
                "A-TO-B",
                "forbidden_dependency",
                source="native.app.bin_app.a",
                target="native.app.bin_app.b",
                include_type_checking=True,
            ),
        ),
        type_reach=True,
    )
    run = subprocess.run(
        [
            "cargo",
            "run",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--target-dir",
            str(tmp_path / "run"),
        ],
        cwd=root / "crates",
        capture_output=True,
        text=True,
        check=True,
    )
    assert run.stdout.strip() == "reached b"
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    frame = validate(root)["frame"]
    assert runtime_status(frame, "A-TO-B") == "UNKNOWN"
    assert_open_pair(frame, "A-TO-B", "native.app.bin_app.a", "native.app.bin_app.b")
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert (
        "compiler facts incomplete: module app::a::hidden at crates/app/src/a.rs" in window["cause"]
    )
    assert window["id"] in frame["rule_windows"]["A-TO-B"]["ids"]
    holds = frame["explain"]["holds"]
    compiler = next(gap for gap in holds["gaps"] if gap["id"] == window["id"])["rust_dispatch"]
    counts = holds["rules"]["WINDOWS-ACCEPTED"]["rust_dispatch_counts"]
    assert counts == {"Incomplete": 1}
    assert compiler["source"] == "native.app.bin_app.a"
    assert compiler["target"] == "native.app.bin_app.b"
    assert compiler["cause"] == "Incomplete"
    assert compiler["configuration"] == "default"
    assert compiler["detail"] == "module app::a::hidden at crates/app/src/a.rs"
    assert compiler["caller"]["file"] == "crates/app/src/a.rs"
    assert compiler["implementation"]["file"] == "crates/app/src/b.rs"
    assert any(gap.get("rust_dispatch") == compiler for gap in frame["collection_gaps"])


@needs_rustc_dev
def test_a_test_only_binary_module_cannot_hold_a_product_pair(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/main.rs": "mod a;\nmod b;\nmod types;\nfn main() { a::run(); }\n",
            "crates/app/src/types.rs": (
                "use crate::b::Value;\npub fn make() -> Value { Value }\npub fn other() {}\n"
            ),
            "crates/app/src/a.rs": (
                '#[cfg(test)]\n#[path = "only_test.rs"]\nmod hidden;\n'
                "pub fn run() { crate::types::other(); }\n"
            ),
            "crates/app/src/only_test.rs": (
                "#[test]\nfn reaches_b() { drop(crate::types::make()); }\n"
            ),
            "crates/app/src/b.rs": (
                "pub struct Value;\n"
                'impl Drop for Value { fn drop(&mut self) { println!("reached b"); } }\n'
            ),
        },
        rules=(
            rule(
                "A-TO-B",
                "forbidden_dependency",
                source="native.app.bin_app.a",
                target="native.app.bin_app.b",
                include_type_checking=True,
            ),
        ),
        type_reach=True,
    )
    run = subprocess.run(
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--bin",
            "app",
            "--target-dir",
            str(tmp_path / "run"),
            "--",
            "--nocapture",
        ],
        cwd=root / "crates",
        capture_output=True,
        text=True,
        check=True,
    )
    assert "reached b" in run.stdout
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    assert runtime_status(validate(root, allow_build=False)["frame"], "A-TO-B") == "UNKNOWN"
    frame = validate(root)["frame"]
    assert runtime_status(frame, "A-TO-B") == "PASS", frame["explained"]


@needs_rustc_dev
def test_a_conditional_binary_source_needs_a_verdict_in_each_active_build(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    target = "native.app.bin_app.worker"
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/Cargo.toml": APP + "[features]\nharness = []\n",
            "crates/app/src/main.rs": (
                "mod worker;\nmod types;\n"
                '#[cfg(any(test, feature = "harness"))]\nmod control;\n'
                '#[cfg(feature = "harness")]\nmod feature;\n'
                "mod shared;\n"
                '#[cfg(test)]\n#[path = "shared.rs"]\nmod test_alias;\n'
                "fn main() {\n"
                '#[cfg(feature = "harness")]\n{ control::run(); feature::run(); }\n'
                "shared::run();\n}\n"
            ),
            "crates/app/src/control.rs": "pub fn run() { crate::types::other(); }\n",
            "crates/app/src/feature.rs": "pub fn run() { drop(crate::types::make()); }\n",
            "crates/app/src/shared.rs": "pub fn run() { drop(crate::types::make()); }\n",
            "crates/app/src/types.rs": (
                "use crate::worker::Value;\npub fn make() -> Value { Value }\npub fn other() {}\n"
            ),
            "crates/app/src/worker.rs": (
                "pub struct Value;\n"
                'impl Drop for Value { fn drop(&mut self) { println!("reached worker"); } }\n'
            ),
        },
        rules=tuple(
            rule(
                name.upper(),
                "forbidden_dependency",
                source=f"native.app.bin_app.{name}",
                target=target,
                include_type_checking=True,
            )
            for name in ("control", "feature", "shared")
        ),
        type_reach=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    for flags, count in (([], 1), (["--features", "app/harness"], 2)):
        run = subprocess.run(
            [
                "cargo",
                "run",
                "--offline",
                "--locked",
                "-p",
                "app",
                "--target-dir",
                str(tmp_path / "run"),
                *flags,
            ],
            cwd=root / "crates",
            capture_output=True,
            text=True,
            check=True,
        )
        assert run.stdout.splitlines() == ["reached worker"] * count

    assert runtime_status(validate(root, allow_build=False)["frame"], "CONTROL") == "UNKNOWN"
    frame = validate(root)["frame"]
    for name in ("feature", "shared"):
        source = f"native.app.bin_app.{name}"
        assert runtime_status(frame, name.upper()) == "UNKNOWN"
        assert_open_pair(frame, name.upper(), source, target)
        hold = next(
            gap["rust_dispatch"]
            for gap in frame["collection_gaps"]
            if gap.get("rust_dispatch", {}).get("source") == source
            and gap["rust_dispatch"]["target"] == target
        )
        assert hold["cause"] == "Reached", hold
        assert hold["configuration"] == ("all-features" if name == "feature" else "default")
    assert runtime_status(frame, "CONTROL") == "PASS", frame["explained"]


@needs_rustc_dev
def test_a_build_script_can_supply_the_module_of_an_inactive_file(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    source, target = "native.app.bin_app.generated", "native.app.bin_app.worker"
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/Cargo.toml": APP + "[features]\nharness = []\n",
            "crates/app/build.rs": (
                'fn main() { std::fs::write(std::path::Path::new(&std::env::var_os("OUT_DIR")'
                '.unwrap()).join("generated.rs"),\n'
                'r#"mod generated { pub fn run() { drop(crate::types::make()); } }"#).unwrap(); }\n'
            ),
            "crates/app/src/main.rs": (
                "mod worker;\nmod types;\n"
                '#[cfg(feature = "harness")]\nmod generated;\n'
                '#[cfg(not(feature = "harness"))]\n'
                'include!(concat!(env!("OUT_DIR"), "/generated.rs"));\n'
                "fn main() { generated::run(); }\n"
            ),
            "crates/app/src/generated.rs": "pub fn run() {}\n",
            "crates/app/src/types.rs": (
                "use crate::worker::Value;\npub fn make() -> Value { Value }\n"
            ),
            "crates/app/src/worker.rs": (
                "pub struct Value;\n"
                'impl Drop for Value { fn drop(&mut self) { println!("reached worker"); } }\n'
            ),
        },
        rules=(
            rule(
                "GENERATED",
                "forbidden_dependency",
                source=source,
                target=target,
                include_type_checking=True,
            ),
        ),
        type_reach=True,
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write("exclude_test_sources = true\n")
    run = subprocess.run(
        [
            "cargo",
            "run",
            "--offline",
            "--locked",
            "-p",
            "app",
            "--target-dir",
            str(tmp_path / "run"),
        ],
        cwd=root / "crates",
        capture_output=True,
        text=True,
        check=True,
    )
    assert run.stdout.splitlines() == ["reached worker"]
    frame = validate(root)["frame"]
    assert runtime_status(frame, "GENERATED") == "UNKNOWN"
    assert_open_pair(frame, "GENERATED", source, target)
