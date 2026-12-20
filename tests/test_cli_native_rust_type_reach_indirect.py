# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1130 and AD-3415: operator permission gate and Rust indirect-call window coverage."""

from __future__ import annotations

import hashlib
import json
import shutil
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, commit_tree, outcome, repository, validate
from rustc_dev_support import needs_rustc_dev
from test_cli_native_rust_type_reach import _facts_run

pytestmark = pytest.mark.skipif(shutil.which("git") is None, reason="the scan needs git")

_MARKER_BUILD = """fn main() {
    std::fs::write("MARKER", "the build script ran").unwrap();
}
"""


def _marked(tmp_path: Path, release_core: Path) -> tuple[Path, Path]:
    marker = tmp_path / "build-script-ran"
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES,
        files={"crates/base/build.rs": _MARKER_BUILD.replace("MARKER", str(marker))},
    )
    return root, marker


def test_the_setting_of_the_repository_alone_runs_no_cargo(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-1130: the repository cannot grant operator trust. No permission, no build script."""
    _facts_run(tmp_path, monkeypatch)
    root, marker = _marked(tmp_path, release_core)
    result = validate(root, allow_build=False)
    frame = result["frame"]
    cause = "The compiler type-reach facts are unavailable: type reach not allowed by the operator"
    reasons = [gap["reason"] for gap in frame["collection_gaps"]]
    assert any(reason.startswith(cause) for reason in reasons), reasons
    assert not marker.exists()
    assert frame["status"] == "UNKNOWN"
    assert frame["rules"]["ASSIGNED"][1] == "PASS"
    for name in ("REQUIRES", "NO-CYCLES"):
        assert frame["rules"][name][1] == "UNKNOWN", frame["rules"]
        assert any("operator_not_allowed" in hold["reason"] for hold in frame["rule_holds"][name])


@needs_rustc_dev
def test_with_the_permission_the_facts_are_produced_as_before(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _facts_run(tmp_path, monkeypatch)
    root, marker = _marked(tmp_path, release_core)
    frame = validate(root, allow_build=True)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["collection_gaps"]
    assert marker.exists()


_INDIRECT = """\
#[inline(never)]
fn invoke<T>(f: fn(T) -> u32, x: T) -> u32 { f(x) }

pub fn run() -> u32 {
    let byte = std::hint::black_box(u32::from as fn(u8) -> u32);
    let word = std::hint::black_box(u32::from as fn(u16) -> u32);
    invoke(byte, 1) + invoke(word, 2)
}
"""

_DYNAMIC = """\
pub mod a { include!("indirect.rs"); }
pub mod b { include!("indirect.rs"); }
pub mod other;

pub trait Work { fn run(&self) -> u32; }
impl Work for u32 { fn run(&self) -> u32 { *self } }

pub fn virtual_call(value: &dyn Work) -> u32 { value.run() }
pub fn fn_call(value: &dyn Fn() -> u32) -> u32 { value() }
pub fn generic_call<F: Fn() -> u32>(value: F) -> u32 { value() }
pub fn direct() -> u32 { generic_call(|| 5) }
pub fn never_used<T>(value: &dyn Work, _t: T) -> u32 { value.run() }
pub fn show(x: u32) -> String { format!("{x} {:?}", "a") }
"""


def _approve_indirect(root: Path, windows: list[dict]) -> None:
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    modules = sorted({row["module"] for row in windows})
    pattern = {
        "id": "REVIEW-INDIRECT",
        "premise_id": "PREMISE-INDIRECT",
        "window_kind": "rust_dispatch",
        "bound": {"modules": modules},
        "members": [
            {
                "module": row["module"],
                "path": row["site"]["owner_file"],
                "anchor": row["anchor"],
                "witness": row["witness"],
            }
            for row in windows
        ],
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "Review the exact Rust call sites.",
    }
    encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":")).encode()
    pattern["entry_digest"] = hashlib.sha256(encoded).hexdigest()
    contract.setdefault("declarations", {})["window_patterns"] = [pattern]
    path.write_text(json.dumps(contract))
    commit_tree(root)


@needs_rustc_dev
def test_indirect_calls_use_the_caller_and_span_and_refuse_legacy_approval(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _facts_run(tmp_path, monkeypatch)
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=(CRATE_RULES[0], CRATE_RULES[2]),
        files={
            "crates/app/src/lib.rs": _DYNAMIC,
            "crates/app/src/indirect.rs": _INDIRECT,
            "crates/app/src/other.rs": "pub fn call(work: &dyn super::Work) -> u32 { work.run() }",
        },
    )
    code, before = outcome(root, allow_build=False)
    assert code == 3, before
    # AD-3426: no permission gives UNKNOWN with its cause; the run is no verdict of the inventory.
    assert before["frame"]["rules"]["NO-CYCLES"][1] == "UNKNOWN", before["frame"]["rules"]
    assert any(
        "operator_not_allowed" in hold["reason"]
        for hold in before["frame"]["rule_holds"]["NO-CYCLES"]
    )

    frame = validate(root)["frame"]
    result = frame["rust_indirect_calls"]
    assert "verdict" not in result, result
    assert result["complete"], result
    # An unapproved site is a FAIL of the inventory that cites the site.
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]
    inventory = frame["windows"]["WINDOWS-ACCEPTED"]
    windows = result["windows"]
    indirect = [w for w in inventory if w["origin"]["kind"] == "indirect_call"]
    assert len(indirect) == len(windows)
    assert all(w["id"].startswith("INDIRECT-") for w in indirect)
    assert all("approval" not in w for w in inventory)
    [generic] = [w for w in inventory if w["origin"]["kind"] != "indirect_call"]
    assert generic["window_kind"] == "rust_dispatch"
    assert generic["origin"] == {"kind": "gap", "id": generic["id"]}
    [site] = generic["evidence"]
    assert frame["locations"][site]["path"] == "crates/app/src/lib.rs"
    assert frame["locations"][site]["line"] == 10
    # Library code inlined into our units (core::fmt) is a door, not a window.
    assert all((root / row["site"]["file"]).is_file() for row in windows), windows
    pointers = [row for row in windows if row["kinds"] == ["fn_pointer"]]
    assert len(pointers) == 2, windows
    assert {row["site"]["caller"].rsplit("::", 1)[-1] for row in pointers} == {"a", "b"}
    span = ("file", "line", "col", "end_line", "end_col")
    assert len({tuple(row["site"][field] for field in span) for row in pointers}) == 1
    assert len({row["anchor"] for row in pointers}) == 2
    virtual = [row for row in windows if row["kinds"] == ["virtual"]]
    assert len(virtual) == 4, windows
    # An uninstantiated generic function still holds its dyn call.
    assert sum(row["site"]["line"] == 12 for row in virtual) == 1, windows
    [child] = [row for row in virtual if row["site"]["caller"].endswith("::other")]
    assert child["site"]["owner_file"] == "crates/app/src/other.rs"
    assert child["module"].endswith(".other")
    _approve_indirect(root, windows)
    code, after = outcome(root)
    assert code == 2, after
    assert "unknown field `bound`" in after["refusal"]["message"]
    assert "frame" not in after


@needs_rustc_dev
def test_an_attested_empty_build_has_complete_indirect_coverage(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _facts_run(tmp_path, monkeypatch)
    root = repository(tmp_path / "repo", release_core, rules=(CRATE_RULES[0], CRATE_RULES[2]))
    empty = validate(root)["frame"]["rust_indirect_calls"]
    assert empty["complete"] and empty["windows"] == []
    assert "verdict" not in empty

    missing = validate(root, allow_build=False)["frame"]["rust_indirect_calls"]
    assert not missing["complete"] and missing["windows"] == []

    # AD-3415: the analysis is `cargo check --release`. A failure in every configuration leaves no
    # analysed unit: the inventory is incomplete, it lists no window, and the verdict is UNKNOWN.
    source = root / "crates/app/src/lib.rs"
    clean = source.read_text()
    source.write_text(
        clean + '\n#[cfg(not(debug_assertions))]\ncompile_error!("release refused");\n'
    )
    commit_tree(root)
    failed_run = validate(root)["frame"]
    failed = failed_run["rust_indirect_calls"]
    assert not failed["complete"] and failed["windows"] == []
    assert failed_run["status"] == "UNKNOWN"

    # One configuration fails and another builds: the windows of the built one are kept, the
    # inventory stays incomplete, and an unapproved window wins over the missing proof.
    manifest = root / "crates/app/Cargo.toml"
    manifest.write_text(manifest.read_text() + "\n[features]\nbad = []\n")
    source.write_text(clean + '\n#[cfg(feature = "bad")]\ncompile_error!("bad refused");\n')
    base = root / "crates/base/src/lib.rs"
    base.write_text(base.read_text() + "\npub fn indirect(call: fn()) { call(); }\n")
    commit_tree(root)
    partial_run = validate(root)["frame"]
    partial = partial_run["rust_indirect_calls"]
    assert not partial["complete"]
    assert partial_run["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert [row["kinds"] for row in partial["windows"]] == [["fn_pointer"]]
