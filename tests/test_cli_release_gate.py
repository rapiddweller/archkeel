# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1980: a published release needs two bound frames and independent approvals."""

import hashlib
import json
import zipfile
from dataclasses import asdict, replace
from pathlib import Path

import pytest
from corpus_support import commit_tree

from tools.release_claims import Claim, ClaimKind
from tools.release_compare import (
    Change,
    ClaimChange,
    Comparison,
    Diagnosis,
    Part,
    Rule,
    RuleChange,
    Snapshot,
    Status,
    Window,
    WindowChange,
    WindowState,
    _compare,
    _windows,
)
from tools.release_gate import Approval, FramePin, FrameTarget, blockers, requirements
from tools.release_system import MEMBER, run_gate, verify_wheel
from tools.release_window_moves import Dispatch, MoveEvidence, Site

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
    assert blockers(pin, snapshot, replace(diff, new_windows=(inert,)), {}) == ()


def test_a_deleted_required_rule_blocks_even_when_the_candidate_passes(evaluated):
    pin, snapshot, diff = evaluated
    diff = replace(diff, rules=(RuleChange("R", snapshot.rules["R"], None),))
    snapshot = replace(snapshot, rules={WINDOWS: snapshot.rules[WINDOWS]})
    assert {row.code for row in blockers(pin, snapshot, diff, {})} == {"required_rule_removed"}


@pytest.fixture
def open_window():
    return Window(
        WINDOWS,
        "OPEN",
        WindowState.OPEN,
        "An unproved call",
        Diagnosis.RUNTIME_SELECTION,
        "src.rs",
        1,
        ("R", WINDOWS),
        "Write an import.",
        "window",
    )


def test_an_old_open_window_keeps_the_inventory_unknown_without_blocking(evaluated, open_window):
    pin, snapshot, diff = evaluated
    snapshot = replace(
        snapshot,
        windows={(WINDOWS, open_window.id): open_window},
        rules={**snapshot.rules, WINDOWS: replace(snapshot.rules[WINDOWS], status=Status.UNKNOWN)},
        frame={**snapshot.frame, "status": "UNKNOWN", "scope": "The runtime effect is unknown."},
    )
    assert blockers(pin, snapshot, diff, {}) == ()
    result = blockers(pin, snapshot, replace(diff, new_windows=(open_window,)), {})
    assert {(row.code, row.rule, row.diagnosis) for row in result} == {
        ("new_window", "R", Diagnosis.RUNTIME_SELECTION),
        ("new_window", WINDOWS, Diagnosis.RUNTIME_SELECTION),
    }


def test_a_removed_window_passes(evaluated, open_window):
    pin, snapshot, diff = evaluated
    assert blockers(pin, snapshot, replace(diff, removed_windows=(open_window,)), {}) == ()


def test_a_proved_window_move_passes(evaluated, open_window):
    pin, snapshot, diff = evaluated
    moved = replace(open_window, id="MOVED", line=2)
    dispatch = Dispatch("a", "b", "Reached", "default")
    evidence = MoveEvidence(
        dispatch,
        dispatch,
        Site("a.rs", None),
        Site("a.rs", None),
        Site("src.rs", 1),
        Site("src.rs", 2),
    )
    diff = replace(diff, moved_windows=(WindowChange(open_window, moved, evidence),))
    snapshot = replace(
        snapshot,
        windows={(WINDOWS, moved.id): moved},
        rules={**snapshot.rules, WINDOWS: replace(snapshot.rules[WINDOWS], status=Status.UNKNOWN)},
        frame={**snapshot.frame, "status": "UNKNOWN"},
    )
    assert blockers(pin, snapshot, diff, {}) == ()


def paired_snapshot(
    snapshot, *, caller="pkg.caller", target="pkg.target", citation="old", closed=False
):
    cause = "The receiver is not bounded."
    payload = "\x1f".join((cause, citation, caller))
    id_ = "UNKNOWN-" + hashlib.sha256(payload.encode()).hexdigest()[:16]
    window = {"id": id_, "cause": cause, "evidence": [citation], "action": "Check the receiver."}
    if closed:
        window["no_effect"] = {"R": "No effect"}
    else:
        window["diagnosis"] = "runtime_selection"
    frame = {
        **snapshot.frame,
        "windows": {WINDOWS: [window]},
        "collection_gaps": [
            {
                "kind": "collection_gap",
                "subjects": [caller],
                "reason": cause,
                "evidence": [citation],
                "rust_dispatch": {"source": caller, "target": target},
            }
        ],
        "contract_digest": "test",
    }
    part = Part("", "archkeel.toml", "contract.json", {}, ("R", WINDOWS))
    return replace(snapshot, frame=frame, parts=(part,), windows=_windows(frame, (part,)))


def test_new_pair_without_rule_effect_is_reported_and_blocks_only_when_open(tmp_path, evaluated):
    pin, snapshot, _ = evaluated
    before = paired_snapshot(snapshot, caller="pkg.other_caller")
    closed = paired_snapshot(snapshot, closed=True)
    opened = paired_snapshot(snapshot)
    [window] = closed.windows.values()
    assert window.pair is not None
    assert opened.windows[window.inventory, window.id].pair == window.pair

    diff = _compare(tmp_path, before, closed)
    assert blockers(pin, closed, diff, {}) == ()
    assert diff.window_pair_report()["new_pairs_without_rule_effect"] == [asdict(window)]

    diff = _compare(tmp_path, before, opened)
    assert diff.window_pair_report()["new_pairs_without_rule_effect"] == []
    assert {row.code for row in blockers(pin, opened, diff, {})} == {"new_window"}


@pytest.mark.parametrize(
    ("base_closed", "candidate_closed", "new_caller", "blocked"),
    [
        (False, False, False, False),
        (True, True, False, False),
        (True, False, False, True),
        (False, False, True, True),
    ],
)
def test_window_pair_ratchet(
    tmp_path, evaluated, base_closed, candidate_closed, new_caller, blocked
):
    pin, snapshot, _ = evaluated
    before = paired_snapshot(snapshot, closed=base_closed)
    after = paired_snapshot(
        snapshot,
        caller="pkg.another_caller" if new_caller else "pkg.caller",
        citation="new",
        closed=candidate_closed,
    )
    diff = _compare(tmp_path, before, after)
    assert bool(blockers(pin, after, diff, {})) is blocked
    open_changes = diff.pair_changes.changed_on_open_pair
    closed_changes = diff.pair_changes.changed_on_closed_pair
    if blocked:
        assert not open_changes and not closed_changes and len(diff.new_windows) == 1
    else:
        [old] = before.windows.values()
        [fresh] = after.windows.values()
        [changed] = closed_changes if base_closed else open_changes
        assert changed.old_ids == (old.id,) and changed.new_id == fresh.id
        assert not diff.new_windows


@pytest.mark.parametrize("change_pair", [False, True])
def test_unchanged_id_cannot_hide_a_reopened_or_different_pair(tmp_path, evaluated, change_pair):
    pin, snapshot, _ = evaluated
    before = paired_snapshot(snapshot, closed=not change_pair)
    after = paired_snapshot(snapshot, target="pkg.another_target" if change_pair else "pkg.target")
    assert before.windows.keys() == after.windows.keys()
    diff = _compare(tmp_path, before, after)
    assert {row.code for row in blockers(pin, after, diff, {})} == {"new_window"}


def test_an_ambiguous_gap_cannot_reuse_a_base_pair(tmp_path, evaluated):
    pin, snapshot, _ = evaluated
    before = paired_snapshot(snapshot)
    after = paired_snapshot(snapshot, citation="new")
    [original] = after.frame["collection_gaps"]
    after.frame["collection_gaps"].append(
        {**original, "rust_dispatch": {"source": "pkg.caller", "target": "pkg.another_target"}}
    )
    after = replace(after, windows=_windows(after.frame, after.parts))
    diff = _compare(tmp_path, before, after)
    assert {row.code for row in blockers(pin, after, diff, {})} == {"new_window"}


@pytest.mark.parametrize("changed_writer", [False, True])
def test_script_pair_uses_the_cited_writer_file(tmp_path, evaluated, changed_writer):
    pin, snapshot, _ = evaluated

    def script(use, writer_path):
        frame = paired_snapshot(snapshot, citation=use).frame
        [window] = frame["windows"][WINDOWS]
        [gap] = frame["collection_gaps"]
        window.update(evidence=[use, "WRITE"], file=writer_path, line=4)
        gap.update(kind="source_resolution_gap", evidence=[use, "WRITE"])
        gap.pop("rust_dispatch")
        frame["locations"] = {
            use: {"path": "src/read.ts"},
            "WRITE": {"path": writer_path, "line": 4},
        }
        frame["topology"] = {
            "modules": [{"name": "pkg.caller", "path": "src/read.ts", "language": "typescript"}]
        }
        part = Part(
            "", "archkeel.toml", "contract.json", {"language": "typescript"}, ("R", WINDOWS)
        )
        return replace(snapshot, frame=frame, parts=(part,), windows=_windows(frame, (part,)))

    base = script("OLD", "writer.js")
    head = script("NEW", "new_writer.js" if changed_writer else "writer.js")
    diff = _compare(tmp_path, base, head)
    assert bool(blockers(pin, head, diff, {})) is changed_writer


def test_a_door_with_a_linked_old_window_still_blocks(evaluated, open_window):
    pin, snapshot, diff = evaluated
    rules = {id_: replace(rule, status=Status.UNKNOWN) for id_, rule in snapshot.rules.items()}
    snapshot = replace(
        snapshot,
        windows={(WINDOWS, open_window.id): open_window},
        rules=rules,
        frame={
            **snapshot.frame,
            "status": "UNKNOWN",
            "rule_windows": {"R": {"count": 1, "ids": ["OPEN"]}},
        },
    )
    assert {(row.code, row.rule) for row in blockers(pin, snapshot, diff, {})} == {
        ("door_undecided", "R")
    }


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


@pytest.mark.parametrize("damage", [None, "unread", "truncated", "missing"])
def test_release_report_needs_a_complete_studio_inventory(tmp_path: Path, monkeypatch, damage):
    root = tmp_path / "checkout"
    root.mkdir()
    config = "system.json"
    (root / ".python-version").write_text("3.11.12\n")
    (root / "pyproject.toml").write_text('[project]\nname = "fixture"\n')
    (root / config).write_text(
        json.dumps(
            {
                "kind": "system",
                "rules": [],
                "parts": [{"id": "studio", "config": "archkeel.toml"}],
            }
        )
    )
    (root / "archkeel.toml").write_text('[scan]\nroots = ["src"]\ncontract = "contract.json"\n')
    (root / "contract.json").write_text('{"components": [], "rules": []}')
    head = commit_tree(root)
    files = {
        name: hashlib.sha256((root / name).read_bytes()).hexdigest()
        for name in (config, "contract.json")
    }
    inventory = "WINDOWS-ACCEPTED/studio"
    rule_ids = {
        "FIXED-RUNTIME-LOAD/studio": ["fixed_runtime_load", "PASS"],
        inventory: ["windows_accepted", "UNKNOWN"],
    }
    findings = [
        {
            "id": "EXISTING",
            "cause": "Computed target",
            "diagnosis": "runtime_selection",
            "action": "Write an import.",
            "evidence": [],
        }
    ]
    rows = {} if damage == "missing" else {inventory: findings}
    coverage = {
        inventory: {"complete": damage != "unread", "count": 2 if damage == "truncated" else 1}
    }
    wheel = tmp_path / "candidate.whl"
    binary = tmp_path / "_native" / "archkeel-core"
    binary.parent.mkdir()
    binary.write_bytes(b"core")
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.write(binary, MEMBER)
    approvals = tmp_path / "approvals.json"
    approvals.write_text("{}")

    def capture(_wheel, checkout, config, **_):
        return {
            "outcome": "verdict",
            "config": str(checkout / config),
            "core": {"path": str(binary)},
            "frame": {
                "status": "UNKNOWN",
                "scope": "A runtime effect is unknown.",
                "unsupported": {},
                "engine": "archkeel-core test",
                "protocol": "archkeel-core-frame-1",
                "rules": rule_ids,
                "windows": rows,
                "window_inventory": coverage,
                "contract_digest": files[config],
                "system": {
                    "document": config,
                    "parts": [{"id": "studio", "config": "archkeel.toml", "rules": list(rule_ids)}],
                },
                "self_test": {
                    "contract": {"rules": {}},
                    "collect": {
                        "contract_files": files,
                        "request": {
                            "snapshot": {"root": str(checkout), "git_head": head, "dirty": False}
                        },
                    },
                },
            },
        }

    monkeypatch.setattr("tools.release_system._capture", capture)
    targets = tuple(FrameTarget(name, root, head, head, config, False) for name in ("self", "ce"))
    output = tmp_path / "report"
    assert run_gate(
        wheel, hashlib.sha256(wheel.read_bytes()).hexdigest(), targets, approvals, output
    ) == (0 if damage is None else 2)
    report = json.loads((output / "self.json").read_text())
    if damage is not None:
        assert report["refusals"] == [
            {
                "missing": "window inventory differs",
                "unread": f"window inventory incomplete: {inventory}",
                "truncated": f"window count differs: {inventory}",
            }[damage]
        ]
    else:
        assert report["rules"][inventory][1] == "UNKNOWN"
        assert report["open_window_count"] == 1
        [window] = report["open_windows"]
        assert (window["id"], window["diagnosis"], window["action"]) == (
            "EXISTING",
            "runtime_selection",
            "Write an import.",
        )
