# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 12: code that no build examined holds the rules that read it, and never passes.

Each case has a control: the same tree without the orphan file or the unbuilt module gives PASS.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

USES_BASE = "use base_crate::make;\npub fn go() { make(); }\n"
CLEAN = USES_BASE


def _frame(
    tmp_path: Path, release_core: Path, monkeypatch, source: str, files=None, requires=("base",)
) -> dict:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES,
        type_reach=True,
        components=(component("base", "base_crate"), component("app", "app", requires)),
        files={"crates/app/src/lib.rs": source, **(files or {})},
    )
    return validate(root)["frame"]


def _holds(frame: dict, cause: str) -> list[str]:
    """The cited files of the REQUIRES audit rows that state this typed cause."""
    rows = [
        row
        for page in frame["explain"]["audit"]["pages"]
        for row in page
        if row["rule"] == "REQUIRES" and row.get("written_cause") == cause
    ]
    return [frame["locations"][evidence]["path"] for row in rows for evidence in row["evidence"]]


@needs_rustc_dev
def test_the_control_tree_passes(tmp_path: Path, release_core: Path, monkeypatch) -> None:
    frame = _frame(tmp_path, release_core, monkeypatch, CLEAN)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]


@needs_rustc_dev
def test_a_source_file_in_no_module_tree_holds_the_rules_that_read_it(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    frame = _frame(
        tmp_path,
        release_core,
        monkeypatch,
        CLEAN,
        {"crates/app/src/orphan.rs": "pub fn lost() {}\n"},
    )
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_module_tree") == ["crates/app/src/orphan.rs"], frame["explain"]


@needs_rustc_dev
def test_a_module_under_an_unbuilt_cfg_holds_the_rules_that_read_it(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + "#[cfg(any())]\nmod win;\n"
    frame = _frame(
        tmp_path, release_core, monkeypatch, source, {"crates/app/src/win.rs": "pub fn w() {}\n"}
    )
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/win.rs"], frame["explain"]
    # The cfg condition is named by the gap of the gated module (AD-383).
    assert any("cfg(any" in gap["reason"] for gap in frame["collection_gaps"]), frame[
        "collection_gaps"
    ]


@needs_rustc_dev
def test_an_item_under_an_unbuilt_cfg_holds_the_rules_that_read_it(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = "#[cfg(any())]\npub fn hidden() { base_crate::make(); }\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/lib.rs"], frame["explain"]


@needs_rustc_dev
def test_an_unbuilt_platform_item_is_listed_without_holding_requires(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + '#[cfg(target_os = "windows")]\npub fn windows_only() {}\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]
    assert frame["platform_coverage"] == [
        {
            "file": "crates/app/src/lib.rs",
            "line": 3,
            "cfg": 'cfg(target_os = "windows")',
        }
    ]


@needs_rustc_dev
def test_a_compiler_loaded_non_rs_source_is_checked(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = '#[path = "other.txt"] mod other;\n'
    files = {
        "crates/app/src/other.txt": "#[cfg(any())]\npub fn hidden() { base_crate::make(); }\n",
        "crates/app/src/data.txt": "this is a text resource, not Rust code\n",
        "crates/app/src/looks_like_rust.txt": "#[cfg(windows)]\npub fn not_code() {}\n",
    }
    source += 'const _RESOURCE: &str = include_str!("data.txt");\n'
    source += 'const _OTHER_RESOURCE: &str = include_str!("looks_like_rust.txt");\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source, files, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/other.txt"]
    assert not frame.get("platform_coverage", []), frame.get("platform_coverage")


@needs_rustc_dev
def test_a_cfg_with_an_unknown_alternative_is_not_just_platform_scope(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = '#[cfg(any(windows, feature = "missing"))]\npub fn hidden() { base_crate::make(); }\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/lib.rs"]


@needs_rustc_dev
def test_a_file_used_as_both_data_and_included_code_is_not_silently_excluded(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = 'include!("shared.txt");\nconst _DATA: &str = include_str!("shared.txt");\n'
    files = {"crates/app/src/shared.txt": "#[cfg(any())]\nimpl NoSuchType {}\n"}
    frame = _frame(tmp_path, release_core, monkeypatch, source, files, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]


@needs_rustc_dev
def test_cfg_removed_from_macro_output_does_not_pass(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = (
        "macro_rules! generated { () => { "
        "#[cfg(any())] fn hidden() { base_crate::make(); }"
        " } }\ngenerated!();\n"
    )
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]


@needs_rustc_dev
def test_cfg_removed_from_an_unnamed_macro_impl_does_not_pass(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = (
        "macro_rules! generated { () => { "
        "#[cfg(any())] impl NoSuchType { fn hidden() { base_crate::make(); } }"
        " } }\ngenerated!();\n"
    )
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]


APP_WITH_FEATURE = """[package]
name = "app"
version = "0.0.0"
edition = "2021"
[dependencies]
base-crate = { path = "../base" }
[features]
dump = []
"""


@needs_rustc_dev
def test_an_indirect_call_behind_a_feature_is_one_window(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    """The window inventory reads the same configurations as the written facts."""
    source = CLEAN + '#[cfg(feature = "dump")]\npub fn dump(call: fn()) { call(); }\n'
    frame = _frame(
        tmp_path, release_core, monkeypatch, source, {"crates/app/Cargo.toml": APP_WITH_FEATURE}
    )
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["id"].startswith("INDIRECT-") and window["file"] == "crates/app/src/lib.rs"
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]
    receipt = frame["rust_indirect_calls"]
    assert receipt["complete"], receipt
