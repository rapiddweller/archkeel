# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1980: a published release needs two bound frames and independent approvals."""

import hashlib
import json
import zipfile
from dataclasses import replace
from pathlib import Path

import pytest
from corpus_support import commit_tree

from tools.release_claims import Claim, ClaimKind
from tools.release_compare import (
    Change,
    ClaimChange,
    Comparison,
    Diagnosis,
    Rule,
    RuleChange,
    Snapshot,
    Status,
    Window,
    WindowState,
)
from tools.release_gate import Approval, FramePin, FrameTarget, blockers, requirements
from tools.release_system import MEMBER, run_gate, verify_wheel

BASE = "a" * 40
HEAD = "b" * 40
WINDOWS = "WINDOWS-ACCEPTED"


@pytest.fixture
def evaluated():
    rule = Rule("complete_requires", Status.PASS, "definition", "premises")
    window_rule = Rule("windows_accepted", Status.PASS, None, "premises")
    pin = FramePin("self", HEAD, "archkeel.toml", {}, {}, {}, {}, ("archkeel",), {})
    snapshot = Snapshot(
        HEAD,
        "archkeel-core test",
        (),
        {},
        {},
        {"R": rule, WINDOWS: window_rule},
        {"status": "PASS", "scope": "complete", "unsupported": {}},
        {},
    )
    diff = Comparison(BASE, HEAD, (), (), (), (), (), (), (), "old", "new", snapshot.engine, {}, {})
    return pin, snapshot, diff


def test_a_proved_no_effect_window_does_not_need_approval(evaluated):
    pin, snapshot, diff = evaluated
    inert = Window(
        WINDOWS,
        "SAME",
        WindowState.NO_EFFECT,
        "cause",
        None,
        "src.rs",
        1,
        ("R", WINDOWS),
        "No effect",
        "window",
    )
    snapshot = replace(snapshot, windows={(WINDOWS, inert.id): inert})
    assert blockers(pin, snapshot, diff, {}) == ()
    assert {
        row.code for row in blockers(pin, snapshot, replace(diff, new_windows=(inert,)), {})
    } == {"new_window"}


def test_a_deleted_required_rule_blocks_even_when_the_candidate_passes(evaluated):
    pin, snapshot, diff = evaluated
    diff = replace(diff, rules=(RuleChange("R", snapshot.rules["R"], None),))
    snapshot = replace(snapshot, rules={WINDOWS: snapshot.rules[WINDOWS]})
    assert {row.code for row in blockers(pin, snapshot, diff, {})} == {"required_rule_removed"}


def test_a_fresh_unknown_lists_the_new_and_open_window(evaluated):
    pin, snapshot, diff = evaluated
    new = Window(
        WINDOWS,
        "NEW",
        WindowState.OPEN,
        "An unproved call",
        Diagnosis.RUNTIME_SELECTION,
        "src.rs",
        1,
        ("R", WINDOWS),
        "Write an import.",
        "window",
    )
    rules = {**snapshot.rules, "R": replace(snapshot.rules["R"], status=Status.UNKNOWN)}
    snapshot = replace(snapshot, windows={(WINDOWS, new.id): new}, rules=rules)
    diff = replace(diff, new_windows=(new,))
    result = blockers(pin, snapshot, diff, {})
    assert {row.code for row in result} == {"door_undecided", "open_window", "new_window"}
    assert {row.rule for row in result if row.code == "open_window"} == {"R", WINDOWS}
    assert all(
        row.diagnosis == Diagnosis.RUNTIME_SELECTION for row in result if row.code == "open_window"
    )


def test_stale_approval_cannot_cover_a_new_input(evaluated):
    pin, snapshot, diff = evaluated
    snapshot = replace(snapshot, frame={**snapshot.frame, "premise": "The runtime supplies X."})
    [wanted] = requirements(pin, snapshot)
    approval = {wanted.id: Approval(wanted.digest, "author", "reviewer")}
    assert not blockers(pin, snapshot, diff, approval)
    same_person = {wanted.id: Approval(wanted.digest, "author", "Author")}
    assert {row.code for row in blockers(pin, snapshot, diff, same_person)} == {"stale_approval"}
    assert {
        row.code
        for row in blockers(
            replace(pin, configs={"archkeel.toml": "altered"}), snapshot, diff, approval
        )
    } == {"stale_approval"}


def test_a_widened_claim_cannot_inherit_its_approval(evaluated):
    pin, snapshot, diff = evaluated
    old = Claim(
        ClaimKind.DECLARED_REACH, "old", None, "architect", None, ("R",), {"loads": ["pkg.a"]}
    )
    new = replace(old, digest="new", content={"loads": ["pkg.a", "pkg.b"]})
    key = ("", ClaimKind.DECLARED_REACH, "LOAD")
    [wanted] = requirements(pin, replace(snapshot, claims={key: old}))
    approval = {wanted.id: Approval(wanted.digest, "author", "reviewer")}
    snapshot = replace(snapshot, claims={key: new})
    diff = replace(diff, claims=(ClaimChange("", "LOAD", Change.CHANGED, old, new, ("loads",)),))
    assert {row.code for row in blockers(pin, snapshot, diff, approval)} == {
        "widened_claim_unapproved"
    }


def test_swapped_wheel_is_refused(tmp_path: Path):
    wheel = tmp_path / "candidate.whl"
    wheel.write_bytes(b"another wheel")
    with pytest.raises(ValueError, match="wheel hash differs"):
        verify_wheel(wheel, "a" * 64)


def test_foreign_bases_are_refused_before_either_wheel_launch(tmp_path: Path, monkeypatch):
    roots = {}
    for name in ("self", "ce"):
        root = tmp_path / name
        root.mkdir()
        (root / ".python-version").write_text("3.11.12\n")
        (root / "README.md").write_text(name)
        roots[name] = (root, commit_tree(root))
    wheel = tmp_path / "candidate.whl"
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.writestr(MEMBER, b"core")
    sha = hashlib.sha256(wheel.read_bytes()).hexdigest()
    approvals = tmp_path / "approvals.json"
    approvals.write_text("{}")
    self_root, self_rev = roots["self"]
    ce_root, ce_rev = roots["ce"]
    targets = (
        FrameTarget("self", self_root, self_rev, ce_rev, "system.json", True),
        FrameTarget("ce", ce_root, ce_rev, self_rev, "archkeel.toml", False),
    )
    monkeypatch.setattr(
        "tools.release_system._capture", lambda *args, **kwargs: pytest.fail("wheel launched")
    )
    output = tmp_path / "report"
    assert run_gate(wheel, sha, targets, approvals, output) == 2
    backlog = json.loads((output / "backlog.json").read_text())
    for name in roots:
        frame = json.loads((output / f"{name}.json").read_text())
        assert frame["wheel_sha256"] == sha
        assert frame["refusals"] and "counts" not in frame
        assert backlog[name]["(frame)"]["refusal"][0]["code"] == "refusal"
