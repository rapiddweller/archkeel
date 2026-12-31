# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A compiled callback is evidence of a written use, not evidence of full coverage."""

import subprocess
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
from rust_resolved_support import _forbid, _parts, _sources
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache

pytestmark = needs_rustc_dev


@pytest.mark.parametrize("callback", ["crate::b::hits", "|| crate::b::hits()"])
def test_observed_generic_instances_do_not_close_the_callback_site(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, callback: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        files=_sources(
            "#[inline(never)] pub fn invoke<F: FnOnce() -> usize>(callback: F) -> usize {\n"
            "    callback()\n}\n"
            f"pub fn run() {{ std::hint::black_box(invoke({callback})); }}\n"
        ),
        components=_parts(),
        rules=(
            *CRATE_RULES[1:],
            _forbid("b"),
            rule("MODULE-CYCLE", "no_component_cycles", level="module"),
            {**_forbid("b"), "id": "NO-S-EXEC", "target_symbol": "S"},
            {**_forbid("b"), "id": "NO-S", "target_symbol": "S", "source_symbol_only": True},
            {**_forbid("b"), "id": "NO-HITS", "target_symbol": "hits", "source_symbol_only": True},
        ),
    )
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--offline"], cwd=root / "crates", check=True
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["NO-A-TO-B"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["NO-HITS"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["MODULE-CYCLE"][1] == "PASS", frame["rules"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["window_kind"] == "rust_dispatch"
    assert window["id"] in frame["rule_windows"]["MODULE-CYCLE"]["ids"]
    [evidence] = window["evidence"]
    assert frame["locations"][evidence]["line"] == 2
    assert frame["locations"][evidence]["path"] == "crates/app/src/a/mod.rs"
    assert frame["rules"]["NO-S-EXEC"][1] == "UNKNOWN", frame["rules"]
    assert frame["rules"]["NO-S"][1] == "PASS", frame["rules"]
    held = {
        rule
        for row in frame["explain"].get("blockers", [])
        if row.get("written_cause") == "generic_or_virtual"
        for rule in row.get("rules", [])
        for site in row["evidence"]
        if frame["locations"][site]["path"] == "crates/app/src/a/mod.rs"
        and frame["locations"][site]["line"] == 2
    }
    assert "NO-S-EXEC" in held
    assert "REQUIRES" not in held
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    assert window["id"] in frame["rule_windows"]["REQUIRES"]["ids"]
    assert "MODULE-CYCLE" not in held
    assert "NO-S" not in held


def test_local_field_proof_is_scoped_and_tracks_the_signature(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    witnesses = []
    for ty in ("u8", "u64"):
        root = repository(
            tmp_path / ty,
            release_core,
            files=_sources(
                "pub struct Holder<F> { pub call: F }\n"
                f"pub fn run<F: FnOnce({ty})>(s: Holder<F>, x: {ty}) {{ (s.call)(x); }}\n"
            ),
            components=_parts(),
            rules=(
                rule("CYCLES", "no_component_cycles", level="module"),
                {**_forbid("b"), "id": "NO-S", "target_symbol": "S", "source_symbol_only": True},
            ),
        )
        frame = validate(root)["frame"]
        assert frame["rules"]["CYCLES"][1] == "PASS"
        assert frame["rules"]["NO-S"][1] == "UNKNOWN"
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
        [window] = frame["windows"]["WINDOWS-ACCEPTED"]
        assert frame["rule_windows"]["CYCLES"]["ids"] == [window["id"]]
        witnesses.append(window["runtime_site"]["witness"]["exact_operation"])
    assert witnesses[0]["anchor"] == witnesses[1]["anchor"]
    assert witnesses[0]["digest"] != witnesses[1]["digest"]
