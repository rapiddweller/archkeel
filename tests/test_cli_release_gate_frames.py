# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the release gate with a complete core frame and an existing open window."""

import hashlib
import json
import zipfile

import pytest
from corpus_support import commit_tree

from tools.release_gate import Code, FrameTarget, read_scan_result, scan_blockers
from tools.release_system import MEMBER, run_gate

INVENTORY = "WINDOWS-ACCEPTED/studio"
DOOR = "FIXED-RUNTIME-LOAD/studio"
WINDOW_REASON = "A runtime effect is unknown."
CONFIG = "system.json"
SCAN = "archkeel.toml"


@pytest.fixture
def release_frame(tmp_path, monkeypatch):
    root = tmp_path / "checkout"
    root.mkdir()
    (root / ".python-version").write_text("3.11.12\n")
    (root / "pyproject.toml").write_text('[project]\nname = "fixture"\n')
    (root / CONFIG).write_text(
        json.dumps({"kind": "system", "rules": [], "parts": [{"id": "studio", "config": SCAN}]})
    )
    (root / SCAN).write_text('[scan]\nroots = ["src"]\ncontract = "contract.json"\n')
    (root / "contract.json").write_text('{"components": [], "rules": []}')
    head = commit_tree(root)
    files = {
        name: hashlib.sha256((root / name).read_bytes()).hexdigest()
        for name in (CONFIG, "contract.json")
    }
    wheel = tmp_path / "candidate.whl"
    binary = tmp_path / "_native" / "archkeel-core"
    binary.parent.mkdir()
    binary.write_bytes(b"core")
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.write(binary, MEMBER)
    approvals = tmp_path / "approvals.json"
    approvals.write_text("{}")

    frame = {
        "status": "UNKNOWN",
        "scope": WINDOW_REASON,
        "unsupported": {"rules": {}, "sections": {}, "report": None},
        "gaps": [],
        "engine": "archkeel-core test",
        "protocol": "archkeel-core-frame-1",
        "rules": {DOOR: ["fixed_runtime_load", "PASS"], INVENTORY: ["windows_accepted", "UNKNOWN"]},
        "explained": {INVENTORY: WINDOW_REASON},
        "unknown_kinds": {INVENTORY: "scope_incomplete"},
        "violations": {},
        "details": {},
        "locations": {},
        "sections": {},
        "collection_gaps": [],
        "beyond": {},
        "measures": None,
        "windows": {
            INVENTORY: [
                {
                    "id": "EXISTING",
                    "cause": "Computed target",
                    "diagnosis": "runtime_selection",
                    "action": "Write an import.",
                    "evidence": [],
                    "file": "src/page.ts",
                    "line": 1,
                }
            ]
        },
        "window_inventory": {INVENTORY: {"complete": True, "count": 1}},
        "contract_digest": files[CONFIG],
        "system": {
            "title": "Fixture",
            "document": CONFIG,
            "scope_complete": True,
            "interfaces": [],
            "parts": [
                {
                    "id": "studio",
                    "title": "Studio",
                    "config": SCAN,
                    "profile": "typescript",
                    "status": "UNKNOWN",
                    "rules": [DOOR, INVENTORY],
                }
            ],
        },
        "self_test": {
            "contract": {"rules": {}},
            "reply": {"files": 1},
            "collect": {
                "contract_files": files,
                "request": {
                    "protocol_version": "9.0.0",
                    "snapshot": {"root": str(root), "git_head": head, "dirty": False},
                    "scope": {"roots": ["src"], "namespace": "studio"},
                    "resolver": {"language": "typescript", "tsconfig": "tsconfig.json"},
                },
            },
        },
    }
    envelope = {"outcome": "verdict", "core": {"path": str(binary)}, "frame": frame}

    def capture(_wheel, checkout, config, **_):
        frame["self_test"]["collect"]["request"]["snapshot"]["root"] = str(checkout)
        return {**envelope, "config": str(checkout / config)}

    monkeypatch.setattr("tools.release_system._capture", capture)
    targets = tuple(FrameTarget(name, root, head, head, CONFIG, False) for name in ("self", "ce"))
    output = tmp_path / "report"

    def run():
        code = run_gate(
            wheel, hashlib.sha256(wheel.read_bytes()).hexdigest(), targets, approvals, output
        )
        report = json.loads((output / "self.json").read_text())
        backlog = json.loads((output / "backlog.json").read_text())["self"]
        rows = [row for rule in backlog.values() for group in rule.values() for row in group]
        return code, report, rows

    return envelope, run


@pytest.mark.parametrize(
    ("damage", "reason"),
    [
        ("unread", f"window inventory incomplete: {INVENTORY}"),
        ("truncated", f"window count differs: {INVENTORY}"),
        ("missing", "window inventories differ"),
    ],
)
def test_release_report_needs_a_complete_studio_inventory(release_frame, damage, reason):
    envelope, run = release_frame
    frame = envelope["frame"]
    if damage == "missing":
        frame["windows"] = {}
    else:
        frame["window_inventory"][INVENTORY].update(complete=damage != "unread", count=2)
    code, report, rows = run()
    assert code == 2
    assert report["refusals"] == [reason]
    assert {row["code"] for row in rows} == {"refusal"}


def test_an_old_window_with_complete_scope_passes(release_frame):
    _, run = release_frame
    code, report, rows = run()
    assert code == 0 and not rows
    assert report["rules"][INVENTORY][1] == "UNKNOWN"
    assert report["open_window_count"] == 1
    [window] = report["open_windows"]
    assert (window["id"], window["diagnosis"], window["action"]) == (
        "EXISTING",
        "runtime_selection",
        "Write an import.",
    )


@pytest.mark.parametrize(
    ("kind", "expected"),
    [
        ("unused_allowance", "unsupported"),
        ("decision.open", "unsupported"),
        ("future_gap", "refusal"),
    ],
)
def test_old_window_does_not_hide_a_gap_in_the_decision(release_frame, kind, expected):
    envelope, run = release_frame
    frame = envelope["frame"]
    subject, reason = f"hygiene:{kind}:contract.json", "The core could not decide a condition."
    frame["unsupported"]["rules"][subject] = reason
    frame["gaps"] = [{"kind": kind, "subject": subject, "reason": reason}]
    code, _, [row] = run()
    assert code == 2 and row["code"] == expected
    if expected == "refusal":
        assert "unknown word" in row["detail"] and kind in row["detail"]
    else:
        assert (row["diagnosis"], row["subject"], row["detail"]) == (kind, subject, reason)


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("scope", "scope_undecided"),
        ("legacy_scope", "scope_undecided"),
        ("fail", "rule_fail"),
        ("section", "refusal"),
        ("report", "refusal"),
        ("reply", "refusal"),
        ("envelope_refusal", "refusal"),
        ("premise", "unapproved"),
        ("window_approval", "unapproved"),
        ("unknown_field", "refusal"),
    ],
)
def test_old_window_does_not_hide_other_blocker_sources(release_frame, source, expected):
    envelope, run = release_frame
    frame = envelope["frame"]
    if source == "scope":
        frame["system"]["scope_complete"] = False
    elif source == "legacy_scope":
        del frame["system"]["scope_complete"]
    elif source == "fail":
        frame["status"] = "FAIL"
    elif source == "section":
        frame["unsupported"]["sections"] = {"unread": "The section did not run."}
    elif source == "report":
        frame["unsupported"]["report"] = "The core could not build the report."
    elif source == "reply":
        frame["self_test"]["reply"] = {"refused": "The reply could not be read."}
    elif source == "envelope_refusal":
        envelope["refusals"] = [{"kind": "collection_refused", "message": "Collection refused."}]
    elif source == "premise":
        frame["premise"] = "Outside code leaves builtins unchanged."
    elif source == "window_approval":
        [window] = frame["windows"][INVENTORY]
        frame["windows"][INVENTORY].append(
            {
                **window,
                "id": "APPROVED",
                "diagnosis": None,
                "approval": {
                    "premise_id": "P-TEST",
                    "decided_by": "agent",
                    "authored_by": "agent",
                    "approved_by": "lead",
                },
            }
        )
        frame["window_inventory"][INVENTORY]["count"] += 1
    else:
        frame["future_blockers"] = []

    code, _, [row] = run()
    assert code == 2 and row["code"] == expected
    if source == "unknown_field":
        assert "unknown field future_blockers" in row["detail"]


def test_an_inventory_does_not_explain_another_parts_unknown(release_frame):
    envelope, _ = release_frame
    parts = envelope["frame"]["system"]["parts"]
    [studio] = parts
    studio["rules"] = [INVENTORY]
    parts.append({**studio, "id": "shell", "rules": [DOOR]})
    [row] = scan_blockers(envelope, base=False).blockers
    assert (row.code, row.subject) == (Code.SCOPE_UNDECIDED, "shell")


@pytest.mark.parametrize(("exit_code", "returncode"), [(2, -15), (2, 0), (3, 3)])
def test_a_scan_process_must_finish_with_the_status_in_its_envelope(exit_code, returncode):
    with pytest.raises(ValueError, match="differs from a valid envelope exit"):
        read_scan_result(json.dumps({"exit_code": exit_code}), returncode)


@pytest.mark.parametrize(
    ("link", "id_", "count", "expected"),
    [
        (None, "EXISTING", 1, "scope_undecided"),
        ({"kind": "window", "rule": INVENTORY}, "ABSENT", 1, "scope_undecided"),
        ({"kind": "window", "rule": INVENTORY}, "EXISTING", 1, None),
        ({"kind": "door", "rule": DOOR}, "HELD", 1, "door_undecided"),
        ({"kind": "window", "rule": INVENTORY}, "EXISTING", 1, "door_undecided"),
        ({"kind": "door", "rule": DOOR}, "ABSENT", 1, "scope_undecided"),
        ({"kind": "window", "rule": INVENTORY}, "EXISTING", 2, "refusal"),
    ],
)
def test_scope_holds_need_complete_typed_links(release_frame, link, id_, count, expected):
    envelope, run = release_frame
    frame = envelope["frame"]
    frame["system"]["scope_complete"] = False
    hold = {
        "kind": "pair_gaps",
        "id": id_,
        "pair": ["pkg.caller", "pkg.target"],
        "cause": "Unproved call.",
    }
    if link is not None:
        hold["link"] = link
    if expected == "door_undecided":
        frame["rules"][DOOR][1] = "UNKNOWN"
        frame["explained"][DOOR] = hold["cause"]
        frame["unknown_kinds"][DOOR] = "scope_incomplete"
    frame["scope_holds"] = {INVENTORY: {"complete": True, "count": count, "holds": [hold]}}

    code, _, rows = run()
    if expected is None:
        assert code == 0 and not rows
        return
    assert code == 2
    [row] = rows
    assert row["code"] == expected
    if expected == "scope_undecided":
        assert (row["subject"], row["detail"]) == ("pkg.caller -> pkg.target", hold["cause"])
    if expected == "door_undecided":
        assert row["rule"] == DOOR
