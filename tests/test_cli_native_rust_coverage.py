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
from rust_repository import CRATE_RULES, component, outcome, repository, validate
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
        components=(component("base", "base_crate"), component("app", "app", requires)),
        files={"crates/app/src/lib.rs": source, **(files or {})},
    )
    return validate(root)["frame"]


def _holds(frame: dict, cause: str) -> list[str]:
    """The cited files of the REQUIRES blocker rows that state this typed cause."""
    rows = [
        row
        for row in frame["explain"].get("blockers", [])
        if "REQUIRES" in row.get("rules", []) and row.get("written_cause") == cause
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
    assert _holds(frame, "outside_configuration") == ["crates/app/src/lib.rs"], frame["explain"]


@needs_rustc_dev
def test_an_item_under_an_unbuilt_cfg_holds_the_rules_that_read_it(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = "#[cfg(any())]\npub fn hidden() { base_crate::make(); }\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/lib.rs"], frame["explain"]
    assert "platform_coverage" not in frame


@needs_rustc_dev
def test_a_mixed_platform_and_feature_cfg_is_not_a_platform_row(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + '#[cfg(any(windows, feature = "missing"))]\npub fn hidden() {}\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert _holds(frame, "outside_configuration") == ["crates/app/src/lib.rs"], frame["explain"]
    assert "platform_coverage" not in frame


@needs_rustc_dev
@pytest.mark.parametrize(("requires", "expected"), [(("base",), "PASS"), ((), "FAIL")])
def test_built_host_platform_module_keeps_its_edges(
    tmp_path: Path, release_core: Path, monkeypatch, requires, expected: str
) -> None:
    frame = _frame(
        tmp_path,
        release_core,
        monkeypatch,
        "#[cfg(unix)]\nmod host;\n",
        files={"crates/app/src/host.rs": CLEAN},
        requires=requires,
    )
    assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
    assert not frame["collection_gaps"]
    assert "platform_coverage" not in frame
    if not requires:
        assert any("base_crate" in row["target"] for row in frame["details"]["REQUIRES"])


@needs_rustc_dev
@pytest.mark.parametrize(("path", "argument"), [("$name", "base_crate"), ("crate::$name", "part")])
@pytest.mark.parametrize(
    ("condition", "expected"), [('#[cfg(target_os = "none")]', "UNKNOWN"), ("", "PASS")]
)
def test_only_a_macro_call_that_the_compiler_expanded_is_read(
    path: str,
    argument: str,
    condition: str,
    expected: str,
    tmp_path: Path,
    release_core: Path,
    monkeypatch,
) -> None:
    source = (
        f"macro_rules! go {{ ($name:ident) => {{ pub fn go() {{ {path}::make(); }} }}; }}\n"
        f"pub mod part {{ pub fn make() {{}} }}\n{condition}\ngo!({argument});\n"
    )
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    reasons = {gap["reason"] for gap in frame["collection_gaps"]}
    unread = {"The scan cannot read all paths in macro go"}
    assert reasons == (unread if condition else set())
    assert frame["rules"]["REQUIRES"][1] == expected


@needs_rustc_dev
def test_an_unbuilt_platform_item_is_listed_and_holds_no_rule(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + '#[cfg(target_os = "no-such-os")]\npub fn other_os_only() {}\n'
    source += "#[cfg(not(unix))]\nmod other_family {}\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]
    assert not _holds(frame, "outside_configuration"), frame["explain"]
    assert frame["platform_coverage"] == [
        {"file": "crates/app/src/lib.rs", "line": 4, "cfg": 'cfg(target_os = "no-such-os")'},
        {"file": "crates/app/src/lib.rs", "line": 6, "cfg": "cfg(not(unix))"},
    ]
    assert "listed and not checked" in frame["premise"], frame["premise"]
    assert "`cfg(test)`" in frame["premise"], frame["premise"]


@pytest.mark.parametrize("module", ["mod other {}", "mod absent;"])
def test_platform_cfg_without_compiler_evidence_stays_unknown(
    tmp_path: Path, release_core: Path, monkeypatch, module: str
) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={"crates/app/src/lib.rs": CLEAN + f"#[cfg(not(unix))] {module}\n"},
        rules=CRATE_RULES,
        components=(component("base", "base_crate"), component("app", "app", ("base",))),
    )
    _, result = outcome(root, allow_build=False)
    frame = result["frame"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    if module.endswith(";"):
        assert any("Module file not found" in gap["reason"] for gap in frame["collection_gaps"])


@needs_rustc_dev
def test_a_missing_module_excluded_by_the_platform_holds_no_rule(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + "#[cfg(not(unix))] mod absent;\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]
    assert not frame["collection_gaps"]
    assert frame["platform_coverage"][0]["cfg"] == "cfg(not(unix))"


@needs_rustc_dev
def test_a_missing_module_with_unknown_feature_stays_unknown(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + '#[cfg(not(unix))] #[cfg(feature = "missing")] mod absent;\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert any("Module file not found" in gap["reason"] for gap in frame["collection_gaps"])


@needs_rustc_dev
def test_a_platform_only_dependency_is_outside_the_checked_scope(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    # AD-2406 amendment (2026-12-26, #3263): a `use` or `mod` behind `#[cfg(...)]` remains an edge
    # in both modes, while a platform-only call stays outside the host scope until decided.
    call_source = "#[cfg(not(unix))] fn other() { base_crate::make(); }\n"
    call_frame = _frame(tmp_path / "call", release_core, monkeypatch, call_source, requires=())
    assert call_frame["rules"]["REQUIRES"][1] == "PASS", call_frame["rules"]
    assert not call_frame["details"].get("REQUIRES")
    assert call_frame["platform_coverage"][0]["cfg"] == "cfg(not(unix))"

    use_source = "#[cfg(not(unix))] mod other { use base_crate::make; }\n"
    use_frame = _frame(tmp_path / "use", release_core, monkeypatch, use_source, requires=())
    assert use_frame["rules"]["REQUIRES"][1] == "FAIL", use_frame["rules"]
    assert any("base_crate" in row["target"] for row in use_frame["details"]["REQUIRES"])
    assert use_frame["platform_coverage"][0]["cfg"] == "cfg(not(unix))"


@needs_rustc_dev
def test_a_platform_gap_does_not_hide_a_production_violation(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = "#[cfg(not(unix))] mod other { use base_crate::make; }\nuse base_crate::make;\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source, requires=())
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["rules"]
    assert any("base_crate" in row["target"] for row in frame["details"]["REQUIRES"])


@needs_rustc_dev
def test_an_unknown_feature_beside_a_platform_row_stays_unknown(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + '#[cfg(not(unix))] mod other {} #[cfg(feature = "missing")] mod unknown {}\n'
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]


@needs_rustc_dev
def test_a_platform_or_test_condition_is_a_platform_row(
    tmp_path: Path, release_core: Path, monkeypatch
) -> None:
    source = CLEAN + "#[cfg(any(windows, test))]\npub fn windows_or_test() {}\n"
    frame = _frame(tmp_path, release_core, monkeypatch, source)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["rules"]
    assert frame["platform_coverage"] == [
        {"file": "crates/app/src/lib.rs", "line": 4, "cfg": "cfg(any(windows, test))"}
    ]


AD = (
    Path(__file__).parent.parent
    / "docs/architecture/decisions/ad-2406-state-rust-platform-coverage.md"
)


@needs_rustc_dev
@pytest.mark.parametrize(
    ("limit", "source", "files"),
    [
        (
            "a `macro_rules!` body",
            "macro_rules! generated { () => { #[cfg(any())] "
            "fn hidden() { base_crate::make(); } } }\n"
            "generated!();\n",
            {},
        ),
        (
            "a file that `include!` loads",
            'include!("shared.rs");\n',
            {"crates/app/src/shared.rs": "#[cfg(any())]\nfn hidden() { base_crate::make(); }\n"},
        ),
    ],
)
def test_a_stated_limit_of_the_cfg_inventory_is_written_down(
    tmp_path: Path, release_core: Path, monkeypatch, limit: str, source: str, files: dict
) -> None:
    """The decision record names this limit of the cfg inventory."""
    frame = _frame(tmp_path, release_core, monkeypatch, source, files, requires=())
    assert "REQUIRES" in frame["rules"], frame
    assert limit in AD.read_text()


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
    # The call through the fn pointer is an unresolved written site (`closure_call`): the rules of
    # its module hold UNKNOWN with that reason, as in `closure_doors`. Red on `release/5.0` too.
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    held = {
        row["written_cause"]
        for row in frame["explain"].get("blockers", [])
        if "REQUIRES" in row.get("rules", []) and row.get("written_cause")
    }
    assert held == {"closure_call"}, held
    receipt = frame["indirect_calls"]
    assert receipt["complete"], receipt
