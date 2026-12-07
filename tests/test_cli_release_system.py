# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A final release needs every rule of the bound system to pass."""

import copy
import hashlib
import json
import subprocess
import zipfile
from pathlib import Path

import pytest

from archkeel.cli.native_scan import identity
from tools import release_system, self_check_gate


@pytest.fixture
def evidence(tmp_path):
    document = {
        "kind": "system",
        "title": "System",
        "rules": [],
        "parts": [
            {"id": "one", "config": "one.toml"},
            {"id": "two", "config": "two.toml"},
        ],
    }
    (tmp_path / "system.json").write_text(json.dumps(document))
    for part in document["parts"]:
        name = part["id"]
        (tmp_path / part["config"]).write_text(f'[scan]\ncontract = "{name}.json"\n')
        (tmp_path / f"{name}.json").write_text(
            json.dumps({"components": [], "rules": [{"id": name, "kind": "test"}]})
        )
    binary = tmp_path / "_native" / "archkeel-core"
    binary.parent.mkdir()
    binary.write_bytes(b"core")
    wheel = tmp_path / "candidate.whl"
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.writestr("archkeel/_native/archkeel-core", b"core")
    files = {
        name: hashlib.sha256((tmp_path / name).read_bytes()).hexdigest()
        for name in ("system.json", "one.json", "two.json")
    }
    frame = {
        "engine": "archkeel-core 1",
        "protocol": "archkeel-core-frame-2",
        "mode": "verification",
        "outcome": "completed",
        "status": "PASS",
        "scope": "complete",
        "contract_digest": files["system.json"],
        "coverage": [],
        "collection_gaps": [],
        "gaps": [],
        "locations": {},
        "sections": {},
        "unsupported": {"sections": {}, "report": None, "rules": {}},
        "measures": None,
        "details": {},
        "violations": {},
        "explained": {},
        "unknown_kinds": {},
        "beyond": {},
        "rules": {
            "one": ["test", "PASS"],
            "two": ["test", "PASS"],
            "FIXED-RUNTIME-LOAD/one": ["fixed_runtime_load", "PASS"],
            "FIXED-RUNTIME-LOAD/two": ["fixed_runtime_load", "PASS"],
            "WINDOWS-ACCEPTED/one": ["windows_accepted", "PASS"],
            "WINDOWS-ACCEPTED/two": ["windows_accepted", "PASS"],
        },
        "system": {
            "title": "System",
            "document": "system.json",
            "interfaces": [],
            "parts": [
                {
                    "id": part["id"],
                    "title": part["id"],
                    "config": part["config"],
                    "responsibilities": [],
                    "forbidden_responsibilities": [],
                    "provides": [],
                    "profile": "python",
                    "status": "PASS",
                    "rules": [
                        part["id"],
                        f"FIXED-RUNTIME-LOAD/{part['id']}",
                        f"WINDOWS-ACCEPTED/{part['id']}",
                    ],
                }
                for part in document["parts"]
            ],
        },
        "self_test": {
            "contract": {"rules": {"one": "test", "two": "test"}},
            "reply": {"files": 2},
            "collect": {
                "contract_files": files,
                "request": {
                    "protocol_version": "10.0.0",
                    "snapshot": {"root": str(tmp_path), "git_head": "a" * 40, "dirty": False},
                    "scope": {"roots": ["."], "namespace": ""},
                    "resolver": {"language": "python", "phase": "imports"},
                },
            },
        },
        "premises": {"one": [{"kind": "external", "subject": "client"}]},
    }
    return tmp_path, wheel, {"core": {"path": str(binary)}, "frame": frame}


def check(evidence):
    root, wheel, result = evidence
    return release_system.check(result, root, "system.json", wheel, "a" * 40)


def test_complete_evidence(evidence):
    assert check(evidence) == []


@pytest.mark.parametrize(
    ("status", "accepted"),
    [("PASS", True), ("CONDITIONAL_PASS", True), ("FAIL", False), ("UNKNOWN", False)],
)
def test_rule_status_policy(evidence, status, accepted):
    evidence[2]["frame"]["rules"]["one"][1] = status
    evidence[2]["frame"]["status"] = status
    assert (check(evidence) == []) is accepted


@pytest.mark.parametrize("status", ["FAIL", "UNKNOWN"])
def test_conditional_aggregate_does_not_hide_an_unaccepted_rule(evidence, status):
    evidence[2]["frame"]["status"] = "CONDITIONAL_PASS"
    evidence[2]["frame"]["rules"]["one"][1] = "CONDITIONAL_PASS"
    evidence[2]["frame"]["rules"]["two"][1] = status
    assert check(evidence)


@pytest.mark.parametrize("case", ["refused", "absent", "no_system"])
def test_missing_or_refused_part_fails_both_gates(evidence, case):
    root, wheel, result = evidence
    result["exit_code"] = 0
    parts = result["frame"]["system"]["parts"]
    if case == "refused":
        parts[1]["rules"] = []
    elif case == "absent":
        parts.pop()
        for rule in ("two", "FIXED-RUNTIME-LOAD/two", "WINDOWS-ACCEPTED/two"):
            del result["frame"]["rules"][rule]
    else:
        del result["frame"]["system"]
    document = json.loads((root / "system.json").read_text())
    system_errors = self_check_gate.problems(result, document)
    release_errors = release_system.check(result, root, "system.json", wheel, "a" * 40)
    if case == "refused":
        assert system_errors == [
            "part: the result has no rules, so it proves nothing",
            "rule FIXED-RUNTIME-LOAD/two has no system part",
            "rule WINDOWS-ACCEPTED/two has no system part",
            "rule two has no system part",
        ]
        assert release_errors == ["part two has missing, repeated or foreign rules"]
    elif case == "absent":
        assert system_errors == ["the system parts differ from the system document"]
        assert release_errors == ["zip() argument 2 is shorter than argument 1"]
    else:
        assert system_errors == ["the result has no system parts, so it proves nothing"]
        assert release_errors == ["'system'"]


@pytest.mark.parametrize("field", ["protocol", "mode", "outcome"])
def test_malformed_verification_is_refused_before_part_checks(evidence, field):
    root, _, result = evidence
    del result["frame"][field]
    document = json.loads((root / "system.json").read_text())
    assert self_check_gate.problems(result, document) == [
        "the result is not a completed verification"
    ]


def test_a_real_dirty_checkout_is_refused(evidence):
    root, wheel, result = evidence
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    subprocess.run(["git", "add", "."], cwd=root, check=True)
    subprocess.run(
        [
            "git",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-qm",
            "init",
        ],
        cwd=root,
        check=True,
    )
    clean = identity(root)
    assert clean is not None and clean[1] is False
    snapshot = result["frame"]["self_test"]["collect"]["request"]["snapshot"]
    snapshot["git_head"] = clean[0]
    assert release_system.check(result, root, "system.json", wheel, clean[0]) == []
    (root / "untracked-source.py").write_text("pass\n")
    dirty = identity(root)
    assert dirty == (clean[0], True)
    snapshot["dirty"] = dirty[1]
    assert release_system.check(result, root, "system.json", wheel, clean[0]) == [
        "snapshot differs"
    ]


@pytest.mark.parametrize(
    "change",
    [
        "missing",
        "duplicate",
        "foreign",
        "wrong_part",
        "unknown",
        "fail",
        "missing_builtin",
        "failed_builtin",
        "wrong_builtin_kind",
        "missing_windows",
        "open_windows",
        "commit",
        "dirty",
        "contract",
        "core",
    ],
)
def test_bad_evidence_is_refused(evidence, change):
    root, wheel, original = evidence
    result = copy.deepcopy(original)
    frame = result["frame"]
    if change == "missing":
        del frame["rules"]["one"]
    elif change == "duplicate":
        frame["system"]["parts"][0]["rules"].append("one")
    elif change == "foreign":
        frame["rules"]["foreign"] = ["test", "PASS"]
    elif change == "wrong_part":
        frame["system"]["parts"][0]["rules"] = ["two"]
    elif change in ("unknown", "fail"):
        frame["rules"]["one"][1] = change.upper()
    elif change == "missing_builtin":
        del frame["rules"]["FIXED-RUNTIME-LOAD/one"]
        frame["system"]["parts"][0]["rules"].remove("FIXED-RUNTIME-LOAD/one")
    elif change == "failed_builtin":
        frame["rules"]["FIXED-RUNTIME-LOAD/one"][1] = "FAIL"
    elif change == "wrong_builtin_kind":
        frame["rules"]["FIXED-RUNTIME-LOAD/one"][0] = "test"
    elif change == "missing_windows":
        del frame["rules"]["WINDOWS-ACCEPTED/one"]
        frame["system"]["parts"][0]["rules"].remove("WINDOWS-ACCEPTED/one")
    elif change == "open_windows":
        frame["rules"]["WINDOWS-ACCEPTED/one"][1] = "UNKNOWN"
    elif change == "commit":
        frame["self_test"]["collect"]["request"]["snapshot"]["git_head"] = "b" * 40
    elif change == "dirty":
        frame["self_test"]["collect"]["request"]["snapshot"]["dirty"] = True
    elif change == "contract":
        (root / "one.json").write_text("{}")
    else:
        Path(result["core"]["path"]).write_bytes(b"other")
    assert release_system.check(result, root, "system.json", wheel, "a" * 40)


def test_duplicate_json_keys_are_refused():
    with pytest.raises(ValueError, match="duplicate"):
        release_system.loads('{"rules":{"one":1,"one":2}}')


def test_final_check_blocks_publication():
    workflow = Path(".github/workflows/release.yml").read_text()
    assert workflow.index("python3 -m tools.release_system") < workflow.index(
        "name: Upload distributions"
    )
    assert "publish:\n    needs: build" in workflow
    assert '"${RELEASE_TAG#v}" == "5.0.0"' in workflow


def test_a_different_checkout_commit_never_starts_the_wheel(evidence, monkeypatch):
    root, wheel, _ = evidence
    monkeypatch.chdir(root)
    commands = []

    def run(command, **kwargs):
        commands.append(command)
        return subprocess.CompletedProcess(command, 0, stdout="b" * 40)

    monkeypatch.setattr(release_system.subprocess, "run", run)
    assert release_system.main(wheel, "a" * 40) == 2
    assert len(commands) == 1


@pytest.mark.parametrize("allow_build", [True, False], ids=["with-facts", "no-permission"])
def test_candidate_run_keeps_the_frame_and_uses_an_isolated_install(
    evidence, monkeypatch, capsys, allow_build
):
    root, wheel, result = evidence
    monkeypatch.chdir(root)
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    if allow_build:
        monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
        result["frame"]["coverage"] = [
            {"source_observations": {"compiler_indirect_calls": {"provenance": {"rustc": "x"}}}}
        ]
    else:
        result["frame"]["rules"]["one"][1] = "UNKNOWN"
        result["frame"]["collection_gaps"] = [
            {
                "reason": "The compiler type-reach facts are unavailable: "
                "type reach not allowed by the operator."
            }
        ]
    pin = root / "tools/rustc-facts/rust-toolchain.toml"
    pin.parent.mkdir(parents=True)
    pin.write_text('[toolchain]\nchannel = "1.97.0"\n')
    commands = []
    rustc = "rustc 1.97.0\nhost: x86_64-unknown-linux-gnu"

    def run(command, **kwargs):
        commands.append((command, kwargs))
        if command[0] == "git":
            return subprocess.CompletedProcess(command, 0, stdout="a" * 40)
        if command[0] == "rustup":
            assert command == ["rustup", "run", "1.97.0", "rustc", "-vV"]
            return subprocess.CompletedProcess(command, 0, stdout=rustc)
        code = 0 if allow_build else 2
        return subprocess.CompletedProcess(
            command, code, stdout=json.dumps({**result, "exit_code": code})
        )

    monkeypatch.setattr(release_system.subprocess, "run", run)
    monkeypatch.setattr(release_system, "SYSTEM", "system.json")
    assert release_system.main(wheel, "a" * 40) == (0 if allow_build else 2)
    saved = json.loads((root / "test-artifacts/release-system.json").read_text())
    facts = (
        "compiler facts used"
        if allow_build
        else "compiler facts unavailable: type reach not allowed by the operator"
    )
    assert saved.pop("release") == {
        "commit": "a" * 40,
        "wheel_sha256": hashlib.sha256(wheel.read_bytes()).hexdigest(),
        "core_sha256": hashlib.sha256(b"core").hexdigest(),
        "rustc": rustc,
        "compiler_facts": facts,
    }
    assert saved == {**result, "exit_code": 0 if allow_build else 2}
    output = capsys.readouterr()
    assert facts in output.out
    if not allow_build:
        assert "rules not accepted: ['one']" in output.err
    command, options = next(
        (command, options) for command, options in commands if command[0] == "uv"
    )
    assert command[:5] == ["uv", "run", "--isolated", "--no-project", "--with"]
    assert command[5] == str(wheel)
    assert options["cwd"] != str(root)
    assert "PYTHONPATH" not in options["env"]
    assert options["env"].get("ARCHKEEL_ALLOW_BUILD") == ("1" if allow_build else None)
