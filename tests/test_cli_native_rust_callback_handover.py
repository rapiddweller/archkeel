# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260: a compiler-bound callback is a door; an erased value can be a window."""

import subprocess
from pathlib import Path

import pytest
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
        type_reach=True,
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    result = validate(root)
    frame = result["frame"]
    assert "rust_indirect_calls" in frame, claims(result)
    assert frame["rust_indirect_calls"]["complete"], frame["collection_gaps"]
    windows = frame["rust_indirect_calls"]["windows"]
    assert not any(
        row["site"]["file"] == "crates/app/src/a.rs" and row["site"]["line"] == 3 for row in windows
    ), windows
    assert not any("callback_handover" in row["kinds"] for row in windows), windows
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["rules"]


@pytest.mark.parametrize("concrete", [True, False], ids=["known-impl", "erased-parameter"])
def test_a_dyn_argument_uses_the_type_at_the_handover(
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
        type_reach=True,
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    frame = validate(root)["frame"]
    windows = frame["rust_indirect_calls"]["windows"]
    if concrete:
        assert frame["rules"]["NO-A-TO-D"][1] == "FAIL", frame["rules"]
        assert ("native.app.a", "native.app.d") in {
            (row["source"], row["target"]) for row in frame["details"]["NO-A-TO-D"]
        }
        assert not windows, windows
    else:
        assert frame["rules"]["NO-A-TO-D"][1] == "UNKNOWN", frame["rules"]
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
        assert any(
            row["site"]["file"] == "crates/app/src/a.rs"
            and row["site"]["line"] == 3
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
        type_reach=True,
    )
    subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=root / "crates", check=True)
    frame = validate(root)["frame"]
    assert frame["rules"]["NO-A-TO-B"][1] == "UNKNOWN", frame["rules"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    windows = frame["rust_indirect_calls"]["windows"]
    assert any(
        row["site"]["file"] == "crates/app/src/a.rs"
        and row["site"]["line"] == 4
        and "callback_handover" in row["kinds"]
        for row in windows
    ), windows
