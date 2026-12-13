# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A written callback stays visible; an erased value does not prove its target."""

import subprocess
from pathlib import Path

import pytest
from core_support import runtime_status
from rust_repository import CRATE_RULES, claims, repository, validate
from rust_resolved_support import _forbid, _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize(
    "call",
    [
        "Option::Some(()).map(|_| crate::b::hits());",
        "invoke(|| crate::b::hits());",
        "std::hint::black_box::<&dyn Fn(&str) -> usize>(&|_: &str| crate::b::hits());",
    ],
    ids=["library", "local", "higher-ranked-dyn"],
)
def test_a_closure_literal_keeps_its_written_body(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, call: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(
            f"pub fn run() {{ {call} }}\nfn invoke(f: impl FnOnce() -> usize) {{ f(); }}\n"
            "#[derive(Debug)] pub struct Pair(pub u8, pub u8);\n"
        ),
        components=_parts(),
        rules=(*CRATE_RULES[1:], _forbid("b")),
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    result = validate(root)
    frame = result["frame"]
    assert "rust_indirect_calls" in frame, claims(result)
    assert frame["rust_indirect_calls"]["complete"], frame["collection_gaps"]
    windows = frame["rust_indirect_calls"]["windows"]
    assert not any(
        row["site"]["file"] == "crates/app/src/a/mod.rs" and row["site"]["line"] == 3
        for row in windows
    ), windows
    assert not any("callback_handover" in row["kinds"] for row in windows), windows
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["rules"]


def _each_rule_alone(frame: dict, forbid: str) -> None:
    """Verify each rule by its own evidence; the aggregate FAIL proves no single PASS (AD-3426).

    A door row PASS says that the complete compiler inventory has no written door for the rule. The
    open callback window links to the rule and makes its runtime verdict FAIL (AD-2260 rule 9).
    """
    rows = {name: (frame["rules"][name][1], runtime_status(frame, name)) for name in frame["rules"]}
    assert rows == {
        "FIXED-RUNTIME-LOAD": ("PASS", "PASS"),
        forbid: ("PASS", "FAIL"),
        "NO-CYCLES": ("PASS", "FAIL"),
        "REQUIRES": ("FAIL", "FAIL"),
        "WINDOWS-ACCEPTED": ("FAIL", "FAIL"),
    }, rows
    # The window is the evidence that holds `forbid`: it is linked to the rule and cited as
    # one violation.
    assert len(frame["rule_windows"][forbid]["ids"]) == 1, frame["rule_windows"]
    assert frame["violations"]["WINDOWS-ACCEPTED"] == 1, frame["violations"]
    assert frame["violations"]["REQUIRES"] > 0, frame["violations"]
    assert forbid not in frame.get("violations", {}), "no written violation of the rule itself"
    assert forbid not in frame.get("rule_holds", {}), "no hold: the open window decides the rule"


@pytest.mark.parametrize("concrete", [True, False], ids=["known-impl", "erased-parameter"])
def test_a_dyn_argument_does_not_infer_an_implementation(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, concrete: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    if concrete:
        source = (
            "pub fn run() {\n    std::hint::black_box::<&dyn crate::t::Tr>(&crate::c::make());\n}\n"
        )
    else:
        source = (
            "pub fn run() {}\n"
            "pub fn forward(value: &dyn crate::t::Tr) {\n"
            "    std::hint::black_box(value);\n}\n"
        )
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(source),
        components=_parts(),
        rules=(*CRATE_RULES[1:], _forbid("d")),
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    frame = validate(root)["frame"]
    windows = frame["rust_indirect_calls"]["windows"]
    _each_rule_alone(frame, "NO-A-TO-D")
    assert any(
        row["site"]["file"] == "crates/app/src/a/mod.rs"
        and row["site"]["line"] == (2 if concrete else 3)
        and "callback_handover" in row["kinds"]
        for row in windows
    ), windows


@pytest.mark.parametrize(
    ("parameter", "operand"),
    [("fn()", "value"), ("Callback", "value.callback")],
    ids=["parameter", "field"],
)
def test_an_erased_pointer_argument_has_a_window(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    parameter: str,
    operand: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    source = (
        "pub struct Callback { pub callback: fn() }\n"
        "pub fn run() {}\n"
        f"pub fn forward(value: {parameter}) {{\n"
        f"    std::hint::black_box({operand});\n}}\n"
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(source),
        components=_parts(),
        rules=(*CRATE_RULES[1:], _forbid("b")),
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    frame = validate(root)["frame"]
    _each_rule_alone(frame, "NO-A-TO-B")
    windows = frame["rust_indirect_calls"]["windows"]
    assert any(
        row["site"]["file"] == "crates/app/src/a/mod.rs"
        and row["site"]["line"] == 4
        and "callback_handover" in row["kinds"]
        for row in windows
    ), windows
