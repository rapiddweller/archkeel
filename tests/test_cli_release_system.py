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
from tools import release_system


@pytest.fixture
def evidence(tmp_path):
    """A system of two parts, `one` and `two`, below one root node with two rules."""
    root = {
        "schema": "archkeel-contract-6",
        "id": "system",
        "responsibilities": ["Hold the two parts."],
        "rules": [{"id": "one", "kind": "test"}, {"id": "two", "kind": "test"}],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(root))
    for name in ("one", "two"):
        (tmp_path / name).mkdir()
        (tmp_path / name / "archkeel.toml").write_text("[scan]\n")
        node = {"schema": "archkeel-contract-6", "id": name, "responsibilities": ["Own it."]}
        (tmp_path / name / ".archkeel.json").write_text(json.dumps(node))
    binary = tmp_path / "_native" / "archkeel-core"
    binary.parent.mkdir()
    binary.write_bytes(b"core")
    wheel = tmp_path / "candidate.whl"
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.writestr("archkeel/_native/archkeel-core", b"core")
    files = {
        name: hashlib.sha256((tmp_path / name).read_bytes()).hexdigest()
        for name in (".archkeel.json", "one/.archkeel.json", "two/.archkeel.json")
    }
    frame = {
        "engine": "archkeel-core 1",
        "protocol": "archkeel-core-frame-2",
        "mode": "verification",
        "outcome": "completed",
        "status": "PASS",
        "scope": "complete",
        "contract_digest": files[".archkeel.json"],
        "coverage": [{"part": "one"}, {"part": "two"}],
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
            "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
            "WINDOWS-ACCEPTED": ["windows_accepted", "PASS"],
        },
        "self_test": {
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
    header = dict(command="validate", outcome="verdict", status="PASS", exit_code=0)
    return tmp_path, wheel, {**header, "core": {"path": str(binary)}, "frame": frame}


def check(evidence):
    root, wheel, result = evidence
    return release_system.check(result, root, wheel, "a" * 40)


def test_complete_evidence(evidence):
    assert check(evidence) == []


@pytest.mark.parametrize(
    ("command", "outcome", "status", "code"),
    [
        ("validate", "delivery_failed", None, 2),
        ("report", "verdict", "PASS", 0),
        ("validate", "verdict", "UNKNOWN", 3),
        ("validate", "verdict", "PASS", 1),
    ],
)
def test_system_rejects_an_accepted_frame_from_a_failed_or_different_command(
    evidence, command, outcome, status, code
):
    root, wheel, result = evidence
    result.update(command=command, outcome=outcome, status=status, exit_code=code)
    captured = release_system.read_scan_result(json.dumps(result), code)
    assert release_system.check(captured, root, wheel, "a" * 40)


@pytest.mark.parametrize(
    ("status", "accepted"),
    [("PASS", True), ("CONDITIONAL_PASS", True), ("FAIL", False), ("UNKNOWN", False)],
)
def test_rule_status_policy(evidence, status, accepted):
    evidence[2]["frame"]["rules"]["one"][1] = status
    evidence[2]["status"] = evidence[2]["frame"]["status"] = status
    assert (check(evidence) == []) is accepted


@pytest.mark.parametrize("status", ["FAIL", "UNKNOWN"])
def test_conditional_aggregate_does_not_hide_an_unaccepted_rule(evidence, status):
    evidence[2]["status"] = evidence[2]["frame"]["status"] = "CONDITIONAL_PASS"
    evidence[2]["frame"]["rules"]["one"][1] = "CONDITIONAL_PASS"
    evidence[2]["frame"]["rules"]["two"][1] = status
    assert check(evidence)


@pytest.mark.parametrize("case", ["absent", "repeated", "foreign", "no_config"])
def test_a_missing_repeated_or_foreign_part_is_refused(evidence, case):
    root, wheel, result = evidence
    coverage = result["frame"]["coverage"]
    if case == "absent":
        coverage.pop()
    elif case == "repeated":
        coverage.append({"part": "two"})
    elif case == "foreign":
        coverage.append({"part": "three"})
    else:
        (root / "two" / "archkeel.toml").unlink()
    assert release_system.check(result, root, wheel, "a" * 40) == [
        "the reported parts differ from the parts of the checkout"
    ]


# Not claimed here (the gate is the integrator's): `self_check_gate.problems` read the retired
# system document, so its checks of a refused part, of a result with no system parts and of a
# malformed verification (`protocol`, `mode`, `outcome`) move with the gate to `validate --system`.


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
    assert release_system.check(result, root, wheel, clean[0]) == []
    (root / "untracked-source.py").write_text("pass\n")
    dirty = identity(root)
    assert dirty == (clean[0], True)
    snapshot["dirty"] = dirty[1]
    assert release_system.check(result, root, wheel, clean[0]) == ["snapshot differs"]


@pytest.mark.parametrize(
    "change",
    [
        "missing",
        "foreign",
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
        "part_contract",
        "core",
    ],
)
def test_bad_evidence_is_refused(evidence, change):
    root, wheel, original = evidence
    result = copy.deepcopy(original)
    frame = result["frame"]
    if change == "missing":
        del frame["rules"]["one"]
    elif change == "foreign":
        frame["rules"]["foreign"] = ["test", "PASS"]
    elif change in ("unknown", "fail"):
        frame["rules"]["one"][1] = change.upper()
    elif change == "missing_builtin":
        del frame["rules"]["FIXED-RUNTIME-LOAD"]
    elif change == "failed_builtin":
        frame["rules"]["FIXED-RUNTIME-LOAD"][1] = "FAIL"
    elif change == "wrong_builtin_kind":
        frame["rules"]["FIXED-RUNTIME-LOAD"][0] = "test"
    elif change == "missing_windows":
        del frame["rules"]["WINDOWS-ACCEPTED"]
    elif change == "open_windows":
        frame["rules"]["WINDOWS-ACCEPTED"][1] = "UNKNOWN"
    elif change == "commit":
        frame["self_test"]["collect"]["request"]["snapshot"]["git_head"] = "b" * 40
    elif change == "dirty":
        frame["self_test"]["collect"]["request"]["snapshot"]["dirty"] = True
    elif change == "contract":
        (root / ".archkeel.json").write_text("{}")
    elif change == "part_contract":
        (root / "one" / ".archkeel.json").write_text("{}")
    else:
        Path(result["core"]["path"]).write_bytes(b"other")
    assert release_system.check(result, root, wheel, "a" * 40)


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
        observed = {"compiler_indirect_calls": {"provenance": {"rustc": "x"}}}
        for row in result["frame"]["coverage"]:
            row["source_observations"] = observed
    else:
        result["status"] = result["frame"]["status"] = "UNKNOWN"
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
        if command[:2] == ["git", "ls-files"]:
            return subprocess.CompletedProcess(
                command, 0, stdout="one/archkeel.toml\0two/archkeel.toml\0"
            )
        if command[0] == "git":
            return subprocess.CompletedProcess(command, 0, stdout="a" * 40)
        if command[0] == "rustup":
            assert command == ["rustup", "run", "1.97.0", "rustc", "-vV"]
            return subprocess.CompletedProcess(command, 0, stdout=rustc)
        code = 0 if allow_build else 3
        return subprocess.CompletedProcess(
            command, code, stdout=json.dumps({**result, "exit_code": code}).encode()
        )

    monkeypatch.setattr(release_system.subprocess, "run", run)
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
    assert saved == {**result, "exit_code": 0 if allow_build else 3}
    output = capsys.readouterr()
    assert facts in output.out
    if not allow_build:
        assert "system status not accepted" in output.err
    command, options = next(
        (command, options) for command, options in commands if command[0] == "uv"
    )
    assert command[:5] == ["uv", "run", "--isolated", "--no-project", "--with"]
    assert command[5] == str(wheel)
    assert options["cwd"] != str(root)
    assert "PYTHONPATH" not in options["env"]
    assert options["env"].get("ARCHKEEL_ALLOW_BUILD") == ("1" if allow_build else None)


@pytest.mark.parametrize("conditional", [False, True])
def test_ce_accepts_the_bound_candidate_frame(evidence, conditional, monkeypatch):
    from test_cli_core_only_boundary import frame

    from archkeel.cli.core_frame import Status

    root, wheel, result = evidence
    commit = "a" * 40
    base = json.loads(frame(Status.PASS))
    contract = json.loads((root / ".archkeel.json").read_text())
    contract["rules"] = [{"id": "R1", "kind": "forbidden_dependency"}]
    (root / ".archkeel.json").write_text(json.dumps(contract))
    digest = hashlib.sha256((root / ".archkeel.json").read_bytes()).hexdigest()
    base["contract_digest"] = digest
    files = result["frame"]["self_test"]["collect"]["contract_files"]
    files[".archkeel.json"] = digest
    base["self_test"]["collect"]["contract_files"] = files
    tree = {
        "issues": [],
        "documents": {name: json.loads((root / name).read_bytes()) for name in files},
        "architecture_revision": base["contract_revision"],
    }
    monkeypatch.setattr(release_system, "read_tree", lambda root, core: tree)
    base["self_test"]["collect"]["request"]["snapshot"] = {
        "root": str(root),
        "git_head": commit,
        "dirty": False,
    }
    published = base["verification"]
    published["revision"] = {
        "git_head": commit,
        "dirty": False,
        "contract_revision": base["contract_revision"],
    }
    for rule, kind in release_system.BUILT_IN_RULES.items():
        base["rules"][rule] = [kind, "PASS"]
        base["self_test"]["contract"]["rules"][rule] = kind
        published["rules"].append(
            dict(id=rule, kind=kind, status="PASS", origin="built_in", rationale=None)
        )
    published.update(declared_rules_count=1, builtin_checks_count=2, evaluated_rules_count=3)
    published["counts"]["PASS"] = 3
    if conditional:
        base["status"] = published["status"] = "CONDITIONAL_PASS"
        base["rules"]["R1"][1] = published["rules"][0]["status"] = "CONDITIONAL_PASS"
        published["counts"].update(PASS=2, CONDITIONAL_PASS=1)
        base["premises"] = {
            "R1": [
                {
                    "kind": "approved_window",
                    "subject": "P1",
                    "approval": {
                        "premise_id": "P1",
                        "decided_by": "architect",
                        "authored_by": "agent",
                        "approved_by": "reviewer",
                        "pattern_id": "entry-1",
                    },
                }
            ]
        }
    result.update(
        command="validate", outcome="verdict", status=base["status"], frame=base, exit_code=0
    )
    monkeypatch.chdir(root)

    def candidate(command, **options):
        assert "--system" not in command and "--isolated" in command
        assert options["cwd"] != root
        return subprocess.CompletedProcess(command, 0, json.dumps(result).encode(), b"")

    monkeypatch.setattr(release_system.subprocess, "check_output", lambda *args, **kwargs: commit)
    monkeypatch.setattr(release_system.subprocess, "run", candidate)
    assert release_system.verify_ce(wheel, commit, root) == 0
    assert json.loads((root / "test-artifacts/release-ce-frame/frame.json").read_text()) == result
    if conditional:
        del base["premises"]
        assert release_system.verify_ce(wheel, commit, root) != 0
    else:
        missing = "one/.archkeel.json"
        saved = files.pop(missing)
        assert release_system.verify_ce(wheel, commit, root) != 0
        files[missing] = saved
        tree["architecture_revision"] = "c" * 64
        assert release_system.verify_ce(wheel, commit, root) != 0
        tree["architecture_revision"] = base["contract_revision"]
        published["revision"]["git_head"] = "b" * 40
        assert release_system.verify_ce(wheel, commit, root) != 0


@pytest.mark.parametrize(
    ("code", "output"),
    [
        (1, "FAIL"),
        (3, "UNKNOWN"),
        (0, "FAIL"),
        (1, "PASS"),
        (2, '{"command":"validate","outcome":"command_refused","status":null,"exit_code":2}'),
        (0, '{"command":"validate","outcome":"verdict","status":"PASS","exit_code":0}'),
        (0, ""),
        (0, "bad"),
    ],
)
def test_ce_keeps_and_refuses_negative_or_invalid_output(evidence, code, output, monkeypatch):
    from test_cli_core_only_boundary import frame

    from archkeel.cli.core_exit import STATUS_EXIT
    from archkeel.cli.core_frame import Status

    root, wheel, _ = evidence
    commit = "a" * 40
    if output in {"PASS", "FAIL", "UNKNOWN"}:
        status = Status(output)
        output = json.dumps(
            dict(
                command="validate",
                outcome="verdict",
                status=status,
                frame=json.loads(frame(status)),
                exit_code=STATUS_EXIT[status],
            )
        )
    monkeypatch.chdir(root)
    monkeypatch.setattr(release_system.subprocess, "check_output", lambda *args, **kwargs: commit)
    monkeypatch.setattr(
        release_system.subprocess,
        "run",
        lambda *args, **kwargs: subprocess.CompletedProcess([], code, output.encode(), b""),
    )
    assert release_system.verify_ce(wheel, commit, root) != 0
    assert (root / "test-artifacts/release-ce-frame/frame.json").read_text() == output


@pytest.mark.parametrize("output", [b'{"status":"FAIL"}\r\n', b"\xff\r\n"])
def test_ce_writes_stdout_bytes_before_decoding(evidence, output, monkeypatch):
    import sys

    root, wheel, _ = evidence
    commit = "a" * 40
    run = subprocess.run

    def candidate(command, **options):
        return run(
            [sys.executable, "-c", f"import sys; sys.stdout.buffer.write({output!r})"], **options
        )

    monkeypatch.chdir(root)
    monkeypatch.setattr(release_system.subprocess, "check_output", lambda *args, **kwargs: commit)
    monkeypatch.setattr(release_system.subprocess, "run", candidate)
    assert release_system.verify_ce(wheel, commit, root) != 0
    assert (root / "test-artifacts/release-ce-frame/frame.json").read_bytes() == output


def test_ce_workflow_requires_full_sha_before_checkout():
    workflow = Path(".github/workflows/release.yml").read_text()
    pin = workflow.index('[[ "$CE_COMMIT" =~ ^[0-9a-f]{40}$ ]]')
    assert pin < workflow.index("name: Check out DATAMIMIC CE")
    assert workflow.index("--ce-root test-artifacts/release-ce") < workflow.index(
        "name: Upload distributions"
    )
