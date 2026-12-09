# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1047: a scan that asks for compiler type-reach facts and gets none says why.

A `PATH` with `git` and no `rustup` simulates a missing toolchain; none is removed.
The verdict is UNKNOWN for the whole scope, with the exact cause in the gaps.
"""

from __future__ import annotations

import json
import os
import shutil
from copy import deepcopy
from pathlib import Path

import pytest
from core_support import run
from rust_repository import (
    APP,
    CRATE_RULES,
    WORKSPACE,
    commit_tree,
    component,
    outcome,
    repository,
    rule,
    validate,
)
from rustc_dev_support import needs_rustc_dev

from archkeel.cli import core_only

pytestmark = pytest.mark.skipif(shutil.which("git") is None, reason="the scan needs git")


def _without_rustup(tmp_path: Path) -> str:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    git = shutil.which("git")
    assert git is not None
    (bin_dir / "git").symlink_to(git)
    return str(bin_dir)


def test_a_missing_toolchain_gives_unknown_with_the_exact_cause(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = repository(tmp_path / "repo", release_core, rules=CRATE_RULES)
    monkeypatch.setenv("PATH", _without_rustup(tmp_path))
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    result = validate(root)
    reasons = [gap["reason"] for gap in result["frame"]["collection_gaps"]]
    cause = (
        "The compiler type-reach facts are unavailable: the pinned Rust toolchain is not installed"
    )
    assert any(reason.startswith(cause) for reason in reasons), reasons
    assert result["frame"]["status"] == "UNKNOWN"
    assert "PASS" not in {row[1] for row in result["frame"]["rules"].values()}


def test_a_scan_without_the_key_reads_no_facts_and_adds_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = repository(tmp_path / "repo", release_core, rules=CRATE_RULES)
    monkeypatch.setenv("PATH", _without_rustup(tmp_path) + os.pathsep + os.environ.get("PATH", ""))
    reasons = [gap["reason"] for gap in validate(root)["frame"]["collection_gaps"]]
    assert not any("type-reach facts" in reason for reason in reasons)


def _facts_run(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))


@needs_rustc_dev
def test_warm_compiler_receipts_keep_the_cold_frame_coverage_and_verdict(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _facts_run(tmp_path, monkeypatch)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root = repository(tmp_path / "repo", release_core, rules=CRATE_RULES)
    cold = validate(root)["frame"]
    warm = validate(root)["frame"]
    assert warm["status"] == cold["status"]
    assert warm["rules"] == cold["rules"]
    cold_coverage = deepcopy(cold["coverage"])
    warm_coverage = deepcopy(warm["coverage"])
    for coverage in (cold_coverage, warm_coverage):
        proven = False
        for part in coverage:
            inventory = part.get("source_observations", {}).get("compiler_indirect_calls")
            if inventory is not None:
                proven |= bool(inventory.get("provenance"))
                inventory.pop("milliseconds", None)
        assert proven
    assert warm_coverage == cold_coverage


def test_without_a_premise_the_complete_facts_decide_and_a_violation_is_a_fail(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # AD-3426: no key asks for the facts and no premise is needed: the rules derive the need.
    # A clean crate is decided on complete facts; without the grant of `app` it is a proven FAIL.
    _facts_run(tmp_path, monkeypatch)
    base = component("base", "base_crate")
    base["public"] = ["native.base_crate:make"]  # a grant gives the public list of the provider
    granted = (base, component("app", "app", ("base",)))
    clean = validate(
        repository(
            tmp_path / "clean",
            release_core,
            rules=CRATE_RULES,
            components=granted,
        )
    )
    assert clean["frame"]["rules"]["REQUIRES"][1] == "PASS", clean["frame"]["explained"]
    assert not any("premise" in gap["reason"] for gap in clean["frame"]["collection_gaps"])
    ungranted = (component("base", "base_crate"), component("app", "app"))
    broken = validate(
        repository(
            tmp_path / "broken",
            release_core,
            rules=CRATE_RULES,
            components=ungranted,
        )
    )
    assert broken["frame"]["rules"]["REQUIRES"][1] == "FAIL", broken["frame"]["explained"]


# AD-3426: the rule under test stays and the written coverage is incomplete in a way that the
# product names.
# Each plant is added to a granted crate that is otherwise PASS; the verdict must be UNKNOWN
# with the named hold and
# the named gap, never PASS. The clean crate is the mutation of each control: it must not
# satisfy the check.
INCOMPLETE = {
    "no usable compiler receipt": (
        {"crates/app/src/lib.rs": "pub fn run( {\n"},
        "cargo_check_failed",
        "compiler type-reach facts are unavailable",
    ),
    "partial coverage: one feature configuration fails to build": (
        {
            "crates/app/Cargo.toml": APP + "[features]\nf = []\n",
            "crates/app/src/lib.rs": '#[cfg(feature = "f")]\ncompile_error!("one feature fails");\n'
            "pub fn run() {}\n",
        },
        "cargo_check_failed",
        "cargo check failed in the all-features configuration",
    ),
    "partial coverage: a release configuration is missing from the analysis": (
        {
            "crates/app/src/lib.rs": "#[cfg(not(debug_assertions))]\n"
            'compile_error!("the release analysis fails");\npub fn run() {}\n'
        },
        "Missing Rust written site coverage",
        None,
    ),
    "partial coverage: a module that the scan cannot resolve (macro-generated)": (
        {
            "crates/app/src/lib.rs": "macro_rules! gen {\n"
            "    () => { pub mod generated { pub fn g() { base_crate::make(); } } };\n}\n"
            "gen!();\npub fn run() {}\n"
        },
        "Missing Rust written site coverage",
        None,
    ),
    "partial coverage: a file in no module tree": (
        {"crates/app/src/orphan.rs": "pub fn x() { base_crate::make(); }\n"},
        "unresolved Rust written sites",
        "Source file is in no module tree",
    ),
    "partial coverage: a cfg gate on a module": (
        {
            "crates/app/src/lib.rs": '#[cfg(feature = "nope")]\nmod gated;\npub fn run() {}\n',
            "crates/app/src/gated.rs": "pub fn g() { base_crate::make(); }\n",
        },
        "unresolved Rust written sites",
        "A cfg condition gates a module",
    ),
}


def _granted() -> tuple[dict, dict]:
    base = component("base", "base_crate")
    base["public"] = ["native.base_crate:make"]
    return (base, component("app", "app", ("base",)))


def _decided(tmp: Path, core: Path, files: dict[str, str] | None) -> tuple[int, dict]:
    root = repository(tmp, core, files, rules=CRATE_RULES, components=_granted())
    return outcome(root, "validate", allow_build=True)


def _holds_unknown_with(result: tuple[int, dict], hold: str, gap: str | None) -> None:
    code, document = result
    frame = document["frame"]
    assert (code, document["status"], frame["rules"]["REQUIRES"][1]) == (2, "UNKNOWN", "UNKNOWN")
    reasons = [item["reason"] for item in frame["rule_holds"]["REQUIRES"]]
    assert any(hold in why for why in reasons), reasons
    if gap is not None:
        assert any(gap in item["reason"] for item in frame["collection_gaps"]), frame[
            "collection_gaps"
        ]


@pytest.mark.parametrize("name", INCOMPLETE)
def test_incomplete_written_coverage_holds_the_rule_unknown_with_a_named_gap(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    files, hold, gap = INCOMPLETE[name]
    _holds_unknown_with(_decided(tmp_path, release_core, files), hold, gap)


@pytest.mark.parametrize("name", INCOMPLETE)
def test_mutation_the_complete_crate_holds_no_coverage_gap(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    # The same check on the crate without the plant: REQUIRES is PASS, so the check must raise.
    _, hold, gap = INCOMPLETE[name]
    with pytest.raises(AssertionError):
        _holds_unknown_with(_decided(tmp_path, release_core, None), hold, gap)


def test_a_declared_premise_without_facts_is_not_named_in_the_receipt(
    tmp_path: Path, release_core: Path
) -> None:
    """AD-1116: a premise declaration does not configure compiler facts."""
    root = repository(tmp_path / "repo", release_core, rules=CRATE_RULES)
    code, result = outcome(root, allow_build=False)
    assert code == 2, result
    # AD-3426: the declaration is no permission and no evidence: UNKNOWN with the cause.
    assert result["outcome"] == "verdict"
    rows = result["frame"]["rules"]
    assert "PASS" not in {rows[name][1] for name in ("REQUIRES", "NO-CYCLES")}, rows
    reasons = [hold["reason"] for hold in result["frame"]["rule_holds"]["REQUIRES"]]
    assert any("operator_not_allowed" in why for why in reasons), reasons


@needs_rustc_dev
def test_a_proven_rust_failure_keeps_its_site_and_has_no_hold(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    shutil.copytree(Path(__file__).resolve().parents[1] / "fixtures" / "P-rust-story", root)
    commit_tree(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    code, result = run("validate", "--root", str(root))
    frame = result["frame"]
    rule = "RESERVATION-NO-STOCK"
    assert code == 1 and result["status"] == "FAIL", result
    assert frame["rules"][rule][1] == "FAIL"
    assert frame["details"][rule][0]["fact_ids"][0].startswith("SITE-")
    # AD-3426: no premise stands beside the proven FAIL; its cited site is the evidence.
    assert rule not in frame.get("rule_holds", {})
    assert rule not in frame.get("premises", {})


@needs_rustc_dev
def test_an_existing_unknown_keeps_its_hold(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    shutil.copytree(Path(__file__).resolve().parents[1] / "fixtures" / "P-rust-story", root)
    contract_path = root / ".archkeel.json"
    contract = json.loads(contract_path.read_text())
    contract["rules"][0]["source"] = "inventory.inventory.not_present"
    contract_path.write_text(json.dumps(contract))
    commit_tree(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    code, result = run("validate", "--root", str(root))
    frame = result["frame"]
    rule = "RESERVATION-NO-STOCK"
    assert code == 2 and result["status"] == "UNKNOWN", result
    assert frame["rules"][rule][1] == "UNKNOWN"
    reasons = [hold["reason"] for hold in frame["rule_holds"][rule]]
    assert any("selects no module" in reason for reason in reasons), reasons
    assert not any("declared but has no approved decision" in reason for reason in reasons)
    assert rule not in frame.get("premises", {})


@needs_rustc_dev
@pytest.mark.parametrize("use_dependency", [False, True], ids=["manifest-only", "written-call"])
@pytest.mark.parametrize("patch_registry", [False, True], ids=["path", "registry-patch"])
def test_cargo_requirement_is_survey_data_until_a_written_site_uses_it(
    tmp_path: Path, release_core: Path, use_dependency: bool, patch_registry: bool
) -> None:
    source = "pub fn run() { base_crate::make(); }\n" if use_dependency else "pub fn run() {}\n"
    files = {"crates/app/src/lib.rs": source}
    if patch_registry:
        files.update(
            {
                "crates/app/Cargo.toml": APP.replace('{ path = "../base" }', '"0.0.0"'),
                "crates/Cargo.toml": WORKSPACE
                + '[patch.crates-io]\nbase-crate = { path = "base" }\n',
            }
        )
    parts = (component("base", "base_crate"), component("app", "app"))
    forbid = rule(
        "FORBID",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        include_type_checking=True,
    )
    root = repository(
        tmp_path / "repo",
        release_core,
        files,
        parts,
        (*CRATE_RULES, forbid),
    )

    result = validate(root)
    frame = result["frame"]
    expected = "FAIL" if use_dependency else "PASS"
    assert {"FORBID", "REQUIRES"} <= frame["rules"].keys(), result["gaps"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
    if patch_registry and not use_dependency:
        assert frame["rules"]["FORBID"][1] == "UNKNOWN", frame["rules"]
        assert any(
            gap["subjects"] == ["native.app"] and "not read" in gap["reason"]
            for gap in frame["collection_gaps"]
        )
    else:
        assert frame["rules"]["FORBID"][1] == expected, frame["rules"]
    assert not any(
        "native.app.cargo_toml" in gap["subjects"] and "registry or git" in gap["reason"]
        for gap in frame["collection_gaps"]
    )
    if use_dependency:
        paths = {
            frame["locations"][site]["path"]
            for finding in frame["details"]["FORBID"]
            for site in finding["evidence"]
        }
        assert paths == {"crates/app/src/lib.rs"}
