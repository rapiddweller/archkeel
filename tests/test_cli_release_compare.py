# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The release compares two bound scans from one repository."""

import hashlib
import json
import subprocess
import zipfile
from pathlib import Path

import pytest

from tools import release_system


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()


def commit(root):
    git(root, "add", ".")
    git(root, "-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "input")
    return git(root, "rev-parse", "HEAD")


def rule_contract(root, loads=()):
    (root / "archkeel.toml").write_text('[scan]\nroots = ["src"]\ncontract = "contract.json"\n')
    (root / "contract.json").write_text(
        json.dumps(
            {
                "components": [],
                "rules": [{"id": "R", "kind": "complete_requires"}],
                "declarations": {
                    "trojan_horse_reach": [
                        {
                            "id": "D-ONE",
                            "premise_id": "P-ONE",
                            "loads": loads,
                            "approved_by": "reviewer",
                            "decided_by": "architect",
                        }
                    ]
                    if loads
                    else [],
                    "premises": [{"id": "P-ONE", "name": "standard_library_unchanged"}],
                },
            }
        )
    )


@pytest.fixture
def repositories(tmp_path):
    root = tmp_path / "head"
    root.mkdir()
    git(root, "init", "-q")
    rule_contract(root, ["pkg.a"])
    (root / "caller.rs").write_text("fn call() { run(); }\n")
    (root / "target.rs").write_text("fn run() {}\n")
    pin = commit(root)
    base = tmp_path / "base"
    git(root, "worktree", "add", "--detach", str(base), pin)
    return root.resolve(), base.resolve(), pin


def scan(root, config, *, changed=False):
    digest = hashlib.sha256((root / "contract.json").read_bytes()).hexdigest()
    windows = (
        [
            {
                "id": "NEW",
                "cause": "Computed target",
                "diagnosis": "runtime_selection",
                "file": "src/run.py",
                "line": 9,
                "action": "Write an import.",
                "evidence": [],
            }
        ]
        if changed
        else []
    )
    return {
        "outcome": "verdict",
        "config": str(root / config),
        "frame": {
            "engine": "archkeel-core probe",
            "protocol": "archkeel-core-frame-1",
            "rules": {
                "R": ["complete_requires", "UNKNOWN" if changed else "PASS"],
                "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
                "WINDOWS-ACCEPTED": ["windows_accepted", "UNKNOWN" if changed else "PASS"],
            },
            "windows": {"WINDOWS-ACCEPTED": windows},
            "rule_windows": {"R": {"ids": ["NEW"], "count": 1}} if changed else {},
            "contract_digest": digest,
            "self_test": {
                "contract": {"rules": {"R": "complete_requires"}},
                "collect": {
                    "contract_files": {"contract.json": digest},
                    "request": {
                        "snapshot": {
                            "root": str(root),
                            "git_head": git(root, "rev-parse", "HEAD"),
                            "dirty": False,
                        }
                    },
                },
            },
        },
    }


def test_same_id_widening_and_new_window(repositories):
    root, base, pin = repositories
    rule_contract(root, ["pkg.a", "pkg.b"])
    commit(root)
    diff = release_system.compare_revisions(
        root,
        base,
        pin,
        "archkeel.toml",
        lambda path, config: scan(path, config, changed=path == root),
    )
    (change,) = diff.claims
    assert change.id == "D-ONE"
    assert change.after.kind == "approval"
    assert change.change == "changed"
    assert change.expanded_fields == ("loads",)
    assert change.before.digest != change.after.digest
    assert change.after.approved_by == "reviewer" and change.after.decided_by == "architect"
    (window,) = diff.new_windows
    assert window.id == "NEW" and window.diagnosis == "runtime_selection"
    assert "R" in window.rules and "R" in diff.affected_rules
    assert {row.id for row in diff.rules} == {"R", "WINDOWS-ACCEPTED"}


def test_removed_approval(repositories):
    root, base, pin = repositories
    rule_contract(root)
    commit(root)
    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)
    (change,) = diff.claims
    assert change.id == "D-ONE" and change.change == "removed"
    assert change.before.approved_by == "reviewer" and change.after is None


def test_added_approval(repositories):
    root, base, _ = repositories
    rule_contract(root)
    pin = commit(root)
    git(base, "checkout", "--detach", pin)
    rule_contract(root, ["pkg.a"])
    commit(root)
    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)
    (change,) = diff.claims
    assert change.change == "added" and change.before is None
    assert change.after.approved_by == "reviewer"
    assert diff.affected_rules == ("WINDOWS-ACCEPTED",)


def test_approval_of_existing_claim_keeps_its_id(repositories):
    root, base, _ = repositories
    file = root / "contract.json"
    legacy = json.loads(file.read_text())
    entry = legacy["declarations"]["trojan_horse_reach"][0]
    for field in ("premise_id", "approved_by", "decided_by"):
        entry.pop(field)
    file.write_text(json.dumps(legacy))
    pin = commit(root)
    git(base, "checkout", "--detach", pin)
    rule_contract(root, ["pkg.a"])
    commit(root)
    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)
    (change,) = diff.claims
    assert change.id == "D-ONE" and change.change == "changed"
    assert change.before.kind == "declared_reach" and change.after.kind == "approval"


def test_external_users_are_bound_to_the_rule_and_symbol(repositories):
    root, base, _ = repositories
    file = root / "contract.json"
    document = json.loads(file.read_text())
    rule = document["rules"][0]
    first = {"symbol": "pkg.api:main", "consumer": "CLI", "rationale": "Run the command."}
    second = {**first, "consumer": "MCP", "rationale": "Start the server."}
    rule.update(kind="unused_public", decided_by="architect", external_users=[first])
    file.write_text(json.dumps(document))
    pin = commit(root)
    git(base, "checkout", "--detach", pin)
    rule["external_users"].append(second)
    file.write_text(json.dumps(document))
    commit(root)

    def capture(path, name):
        result = scan(path, name)
        result["frame"]["rules"]["R"][0] = "unused_public"
        result["frame"]["self_test"]["contract"]["rules"]["R"] = "unused_public"
        return result

    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)
    (change,) = diff.claims
    assert change.id == "R:pkg.api:main" and change.change == "changed"
    assert change.expanded_fields == ("external_users",) and change.after.decided_by == "architect"
    assert diff.affected_rules == ("R",)


@pytest.mark.parametrize("bom", [False, True], ids=["plain", "bom"])
def test_identical_revision_has_an_empty_diff(repositories, bom):
    root, base, pin = repositories
    if bom:
        config = root / "archkeel.toml"
        config.write_text(config.read_text(), encoding="utf-8-sig")
        pin = commit(root)
        git(base, "checkout", "--detach", pin)
    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)
    assert not diff.claims and not diff.new_windows and not diff.rules and not diff.affected_rules


def test_foreign_base_is_refused_before_scan(repositories, tmp_path):
    root, _, _ = repositories
    foreign = tmp_path / "foreign"
    git(root, "clone", "-q", str(root), str(foreign))
    pin = git(foreign, "rev-parse", "HEAD")
    with pytest.raises(ValueError, match="repository"):
        release_system.compare_revisions(root, foreign, pin, "archkeel.toml", scan)


def test_a_base_that_is_not_an_ancestor_is_refused(repositories):
    root, base, _ = repositories
    rule_contract(root, ["pkg.c"])
    commit(root)
    rule_contract(base, ["pkg.b"])
    pin = commit(base)
    with pytest.raises(ValueError, match="not an ancestor"):
        release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)


def test_different_contract_identity_is_refused(repositories):
    root, base, pin = repositories
    (root / "old.json").write_bytes((root / "contract.json").read_bytes())
    config = root / "archkeel.toml"
    config.write_text(config.read_text().replace("contract.json", "old.json"))
    commit(root)

    def capture(path, name):
        result = scan(path, name)
        if path == root:
            files = result["frame"]["self_test"]["collect"]["contract_files"]
            files["old.json"] = files.pop("contract.json")
        return result

    with pytest.raises(ValueError, match="contract identity differs"):
        release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)


@pytest.mark.parametrize("tampered", ["revision", "contract", "rule", "kind", "inventory"])
def test_unbound_or_incomplete_frame_is_refused(repositories, tampered):
    root, base, pin = repositories

    def capture(path, name):
        result = scan(path, name)
        if path != base:
            return result
        frame = result["frame"]
        if tampered == "revision":
            frame["self_test"]["collect"]["request"]["snapshot"]["git_head"] = "1" * 40
        elif tampered == "contract":
            frame["self_test"]["collect"]["contract_files"]["contract.json"] = "2" * 64
        elif tampered == "rule":
            frame["rules"].pop("R")
        elif tampered == "kind":
            frame["rules"]["R"][0] = "other_rule"
        else:
            frame["windows"] = {}
        return result

    with pytest.raises(ValueError):
        release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)


def test_a_dirty_checkout_is_refused_before_scan(repositories):
    root, base, pin = repositories
    (root / "untracked.py").write_text("pass\n")
    with pytest.raises(ValueError, match="dirty checkout"):
        release_system.compare_revisions(root, base, pin, "archkeel.toml", scan)


def test_a_changed_inside_rule_keeps_its_scoped_identity(repositories):
    root, base, _ = repositories
    contract = root / "contract.json"
    mounted = root / "mounted.json"
    definition = json.loads(contract.read_text())
    definition["components"] = [{"label": "mounted", "inside": "mounted.json"}]
    contract.write_text(json.dumps(definition))
    nested = {"components": [], "rules": [{"id": "R", "kind": "complete_requires"}]}
    mounted.write_text(json.dumps(nested))
    pin = commit(root)
    git(base, "checkout", "--detach", pin)
    nested["rules"][0]["source"] = "pkg.specific"
    mounted.write_text(json.dumps(nested))
    commit(root)

    def capture(path, name):
        result = scan(path, name)
        frame = result["frame"]
        frame["rules"]["mounted:R"] = ["complete_requires", "PASS"]
        frame["self_test"]["contract"]["rules"]["mounted:R"] = "complete_requires"
        frame["self_test"]["collect"]["contract_files"]["mounted.json"] = hashlib.sha256(
            (path / "mounted.json").read_bytes()
        ).hexdigest()
        return result

    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)
    assert diff.base_contracts["mounted.json"] != diff.candidate_contracts["mounted.json"]
    (change,) = diff.rules
    assert change.id == "mounted:R" and change.before.status == change.after.status == "PASS"
    assert diff.affected_rules == ("mounted:R",)


def test_report_includes_added_approved_and_no_effect_windows(repositories):
    root, base, pin = repositories
    rule_contract(root, ["pkg.c"])
    commit(root)

    def capture(path, name):
        result = scan(path, name)
        if path == root:
            result["frame"]["windows"]["WINDOWS-ACCEPTED"] = [
                {
                    "id": "APPROVED",
                    "cause": "Run supplied code",
                    "action": "Approved",
                    "evidence": [],
                    "approval": {"premise_id": "P-ONE"},
                },
                {
                    "id": "NO-EFFECT",
                    "cause": "Unbounded receiver",
                    "action": "No effect",
                    "evidence": [],
                    "no_effect": {"R": "No return path"},
                },
            ]
        return result

    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)
    assert [(row.id, row.state, row.diagnosis) for row in diff.new_windows] == [
        ("APPROVED", "approved", None),
        ("NO-EFFECT", "no_effect", None),
    ]
    assert diff.affected_rules == ("R", "WINDOWS-ACCEPTED")


def test_same_window_id_can_change_content_without_a_verdict_change(repositories):
    root, base, pin = repositories
    rule_contract(root, ["pkg.a", "pkg.b"])
    commit(root)

    def capture(path, name):
        result = scan(path, name, changed=True)
        if path == root:
            result["frame"]["windows"]["WINDOWS-ACCEPTED"][0]["diagnosis"] = "build_effect"
        return result

    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)
    (change,) = diff.changed_windows
    assert change.before.id == change.after.id == "NEW"
    assert (
        change.before.diagnosis == "runtime_selection" and change.after.diagnosis == "build_effect"
    )
    assert not diff.new_windows and not diff.rules


@pytest.mark.parametrize("change", ["move", "caller", "cause", "target", "ambiguous", "sampled"])
def test_a_move_needs_unique_compiler_and_git_evidence(repositories, change):
    root, base, pin = repositories
    (root / "caller.rs").write_text("// Renumber the call.\nfn call() { run(); }\n")
    git(root, "mv", "target.rs", "impl.rs")
    commit(root)

    def capture(path, name):
        result = scan(path, name, changed=True)
        frame = result["frame"]
        after = path == root
        id_ = "NEW" if after else "OLD"
        window = frame["windows"]["WINDOWS-ACCEPTED"][0]
        window.update(id=id_, file="caller.rs", line=2 if after else 1)
        frame["rule_windows"]["R"]["ids"] = [id_]
        dispatch = {
            "source": "pkg.caller",
            "target": "pkg.target",
            "cause": "Reached",
            "configuration": "default",
            "caller": {"file": "caller.rs", "line": window["line"]},
            "implementation": {"file": "impl.rs" if after else "target.rs", "line": 1},
        }
        if after and change in {"caller", "cause", "target"}:
            field = "source" if change == "caller" else change
            dispatch[field] = "different"
        holds = [{"id": id_, "rules": ["R"], "rust_dispatch": dispatch}]
        if after and change == "ambiguous":
            frame["windows"]["WINDOWS-ACCEPTED"].append({**window, "id": "ALSO"})
            holds.append({**holds[0], "id": "ALSO"})
        frame["explain"] = {"holds": {"gaps": [] if after and change == "sampled" else holds}}
        return result

    diff = release_system.compare_revisions(root, base, pin, "archkeel.toml", capture)
    if change == "move":
        (moved,) = diff.moved_windows
        assert moved.before.id == "OLD" and moved.after.id == "NEW"
        assert moved.evidence is not None
        assert moved.evidence.target_before.path == "target.rs"
        assert moved.evidence.target_after.path == "impl.rs"
        assert not diff.new_windows and not diff.removed_windows
    else:
        assert not diff.moved_windows
        assert "NEW" in {window.id for window in diff.new_windows}
        assert [window.id for window in diff.removed_windows] == ["OLD"]


@pytest.mark.parametrize("bad_base_core", [False, True])
def test_compare_command_binds_both_runs_to_the_wheel(
    repositories,
    tmp_path,
    monkeypatch,
    bad_base_core,
):
    root, _, pin = repositories
    rule_contract(root, ["pkg.a", "pkg.b"])
    (root / ".gitignore").write_text("generated.py\n")
    head = commit(root)
    (root / "generated.py").write_text("pass\n")
    wheel = tmp_path / "wheel.whl"
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.writestr(release_system.MEMBER, b"core")
    core = tmp_path / "_native" / "archkeel-core"
    core.parent.mkdir()
    out = tmp_path / "comparison.json"
    scanned = []

    def capture(candidate_wheel: Path, path: Path, name: str, *, topology: bool):
        assert candidate_wheel == wheel
        assert topology
        scanned.append(path)
        result = scan(path, name)
        assert not (path / "generated.py").exists()
        is_base = git(path, "rev-parse", "HEAD") == pin
        core.write_bytes(b"other" if is_base and bad_base_core else b"core")
        result["core"] = {"path": str(core)}
        return result

    monkeypatch.setattr(release_system, "_capture", capture)
    status = release_system.cli(
        [
            "compare",
            str(wheel),
            pin,
            "--root",
            str(root),
            "--config",
            "archkeel.toml",
            "--output",
            str(out),
        ]
    )
    assert len(set(scanned)) == 2
    assert all(path != root and not path.exists() for path in scanned)
    if bad_base_core:
        assert status == 2 and not out.exists()
    else:
        assert status == 0
        report = json.loads(out.read_text())
        assert report["base"] == pin and report["candidate"] == head
        assert report["core_sha256"] == hashlib.sha256(b"core").hexdigest()
