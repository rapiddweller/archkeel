# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The self-check gate rejects missing evidence, FAIL and UNKNOWN.

Each case runs `tools/self_check_gate.py` as a process on a real result of the core.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from self_check_support import FIXTURES, ROOT, RULE, gate, real, save, violation, worse


@pytest.mark.parametrize(
    ("directory", "statement"),
    [(ROOT, "from tools import self_check_gate"), (ROOT / "tools", "import self_check_gate")],
)
def test_import_without_pythonpath_preserves_sys_path(directory: Path, statement: str) -> None:
    env = os.environ.copy()
    env.pop("PYTHONPATH", None)
    subprocess.run(
        [
            sys.executable,
            "-c",
            f"import sys; before = sys.path[:]; {statement}; assert sys.path == before",
        ],
        cwd=directory,
        env=env,
        check=True,
        timeout=30,
    )


def red(done, *shown: str) -> None:  # type: ignore[no-untyped-def]
    assert done.returncode == 1, done.stdout
    assert "self-check gate: RED (exit 1)" in done.stdout
    for text in shown:
        assert text in done.stdout, done.stdout


def test_a_real_result_with_an_unknown_rule_and_a_gap_is_red() -> None:
    result = real("base.json")
    assert result["frame"]["status"] == "UNKNOWN" and result["exit_code"] == 2
    done = gate(str(FIXTURES / "frame2.json"))
    red(done, "UNKNOWN")


def test_an_all_pass_result_without_a_gap_is_historical(tmp_path: Path) -> None:
    result = real("base.json")
    worse("PASS", result)
    result["gaps"] = []
    result["frame"]["collection_gaps"] = []
    result["frame"]["status"] = "PASS"
    result["status"] = "PASS"
    result["exit_code"] = 0
    done = gate(save(tmp_path, "r.json", result))
    assert done.returncode == 2 and "HISTORICAL" in done.stdout
    assert "4 rules PASS, 0 CONDITIONAL PASS, 0 FAIL, 0 UNKNOWN" in done.stdout


def test_more_gaps_and_a_changed_rule_set_keep_unknown_red(tmp_path: Path) -> None:
    result = real("base.json")
    result["gaps"] = result["gaps"] * 50
    result["frame"]["rules"]["NEW-RULE"] = ["forbidden_dependency", "UNKNOWN"]
    red(gate(save(tmp_path, "r.json", result)), "NEW-RULE is UNKNOWN")


def test_a_fail_or_a_violation_is_red_and_the_log_names_it(tmp_path: Path) -> None:
    result = real("base.json")
    violation(result)
    red(gate(save(tmp_path, "r.json", result)), f"rule {RULE} is FAIL", "violation:")


def test_the_log_shows_ten_violations_and_counts_the_rest(tmp_path: Path) -> None:
    result = real("base.json")
    violation(result, 500)
    done = gate(save(tmp_path, "r.json", result))
    red(done, "and 490 more violations")
    assert len(done.stdout.splitlines()) < 20


@pytest.mark.parametrize(
    "result",
    [
        {"status": "UNKNOWN", "exit_code": 2, "refusal": {"kind": "core_error", "message": "x"}},
        "",
        "{not json",
        "[]",
        {"exit_code": 2},
        {"frame": {"rules": {}}, "exit_code": 2},
        {"frame": {"rules": {"R": ["k"]}}, "exit_code": 2},
    ],
)
def test_no_usable_answer_is_red(tmp_path: Path, result: object) -> None:
    done = gate(save(tmp_path, "r.json", result))  # type: ignore[arg-type]
    red(done)


def test_a_refusal_names_its_kind_and_a_missing_file_names_itself(tmp_path: Path) -> None:
    red(gate(str(FIXTURES / "refused.json")), "refusal: core_error")
    red(gate(str(tmp_path / "absent.json")), "is missing")


def test_a_status_the_core_never_writes_is_red(tmp_path: Path) -> None:
    result = real("base.json")
    worse("MAYBE", result)
    red(gate(save(tmp_path, "r.json", result)), "not PASS, CONDITIONAL_PASS, FAIL or UNKNOWN")


@pytest.mark.parametrize("system", [False, True])
@pytest.mark.parametrize("status", [None, "MAYBE"])
def test_missing_or_invalid_frame_status_is_red(
    tmp_path: Path, system: bool, status: str | None
) -> None:
    frame = system_frame(tmp_path) if system else real("base.json")["frame"]
    if status is None:
        frame.pop("status")
    else:
        frame["status"] = status
    red(gate(save(tmp_path, "status.json", frame)), f"the frame has an invalid status: {status}")


def test_an_exit_code_that_its_statuses_do_not_give_is_red(tmp_path: Path) -> None:
    unknown = real("base.json")
    unknown["exit_code"] = 0  # UNKNOWN must not read as PASS
    red(gate(save(tmp_path, "u.json", unknown)), "exit code 0 differs from 2")
    counted = real("base.json")
    violation(counted)
    counted["frame"]["details"] = {}
    red(gate(save(tmp_path, "c.json", counted)), "counts 1 violations and lists 0")


def test_a_newline_in_a_message_never_starts_a_log_line(tmp_path: Path) -> None:
    refused = {"refusal": {"kind": "k", "message": "a\n::error::boom"}, "exit_code": 2}
    done = gate(save(tmp_path, "r.json", refused))
    red(done)
    assert [line for line in done.stdout.splitlines() if line.startswith("::")] == []


def system_frame(tmp_path: Path, **changes: object) -> dict[str, object]:
    """The bare frame of a system run: two parts, each with its own rules (AD-1380)."""
    result = real("base.json")
    worse("UNKNOWN", result)
    frame = result["frame"]
    frame["rules"]["SHELL-RULE"] = ["forbidden_dependency", "PASS"]
    frame["system"] = {
        "parts": [
            {
                "id": "core",
                "status": "UNKNOWN",
                "rules": [r for r in frame["rules"] if r != "SHELL-RULE"],
            },
            {"id": "shell", "status": "PASS", "rules": ["SHELL-RULE"]},
        ]
    }
    (tmp_path / "system.json").write_text(json.dumps({"parts": [{"id": "core"}, {"id": "shell"}]}))
    frame.update(changes)
    return frame  # type: ignore[no-any-return]


def test_a_system_frame_with_an_unknown_part_is_red_and_needs_no_envelope(tmp_path: Path) -> None:
    done = gate(save(tmp_path, "s.json", system_frame(tmp_path)))
    red(done, "core: rule", "UNKNOWN")


def test_a_fail_or_a_violation_in_one_part_fails_the_system_and_names_the_part(
    tmp_path: Path,
) -> None:
    frame = system_frame(tmp_path)
    frame["rules"]["SHELL-RULE"][1] = "FAIL"  # type: ignore[index]
    frame["details"] = {"SHELL-RULE": [{"source": "a", "target": "b"}]}
    frame["violations"] = {"SHELL-RULE": 1}
    red(
        gate(save(tmp_path, "s.json", frame)), "shell: rule SHELL-RULE is FAIL", "shell: violation:"
    )


def test_a_part_without_rows_in_the_frame_proves_nothing(tmp_path: Path) -> None:
    frame = system_frame(tmp_path)
    del frame["rules"]["SHELL-RULE"]  # type: ignore[attr-defined]
    red(gate(save(tmp_path, "s.json", frame)), "shell: the result has no rules")
    red(gate(save(tmp_path, "e.json", system_frame(tmp_path, system={"parts": []}))), "no parts")


def test_a_missing_part_and_its_rules_are_red(tmp_path: Path) -> None:
    (tmp_path / "system.json").write_text(json.dumps({"parts": [{"id": "core"}, {"id": "shell"}]}))
    frame = {
        "protocol": "archkeel-core-frame-2",
        "mode": "verification",
        "outcome": "completed",
        "contract_digest": "0" * 64,
        "status": "PASS",
        "rules": {"CORE": ["kind", "PASS"]},
        "system": {"parts": [{"id": "core", "rules": ["CORE"]}]},
    }
    red(gate(save(tmp_path, "missing-part.json", frame)), "system parts differ")


def test_a_conditional_pass_result_is_historical(tmp_path: Path) -> None:
    result = real("base.json")
    worse("CONDITIONAL_PASS", result)
    result["gaps"] = []
    result["frame"]["collection_gaps"] = []
    result["frame"]["status"] = "CONDITIONAL_PASS"
    result["status"] = "CONDITIONAL_PASS"
    result["exit_code"] = 0
    done = gate(save(tmp_path, "r.json", result))
    assert done.returncode == 2 and "HISTORICAL" in done.stdout
    assert "3 rules PASS, 1 CONDITIONAL PASS" in done.stdout


@pytest.mark.parametrize(
    ("status", "code", "accepted"),
    [("PASS", 0, True), ("CONDITIONAL_PASS", 0, True), ("FAIL", 1, False), ("UNKNOWN", 2, False)],
)
def test_rule_status_policy(tmp_path: Path, status: str, code: int, accepted: bool) -> None:
    result = real("base.json")
    worse(status, result)
    result["frame"]["status"] = status
    result["status"] = status
    result["exit_code"] = code
    done = gate(save(tmp_path, "policy.json", result))
    assert (done.returncode == 2 and "HISTORICAL" in done.stdout) is accepted, done.stdout


@pytest.mark.parametrize("system", [False, True])
def test_an_overall_fail_with_no_fail_rows_is_red(tmp_path: Path, system: bool) -> None:
    frame = system_frame(tmp_path) if system else real("base.json")["frame"]
    frame["status"] = "FAIL"
    red(
        gate(save(tmp_path, "fail.json", {"frame": frame, "status": "FAIL", "exit_code": 1})),
        "the frame status is FAIL",
    )


@pytest.mark.parametrize("status", ["FAIL", "PASS"])
def test_an_unassigned_rule_or_violation_is_red(tmp_path: Path, status: str) -> None:
    frame = system_frame(tmp_path)
    frame["rules"]["UNASSIGNED"] = ["forbidden_dependency", status]  # type: ignore[index]
    if status == "PASS":
        frame["details"] = {"UNASSIGNED": [{"source": "a", "target": "b"}]}
        frame["violations"] = {"UNASSIGNED": 1}
    red(gate(save(tmp_path, "unassigned.json", frame)), "rule UNASSIGNED has no system part")


def test_a_system_exit_code_must_match_its_status(tmp_path: Path) -> None:
    frame = system_frame(tmp_path)
    result = {"frame": frame, "status": "UNKNOWN", "exit_code": 0}
    red(gate(save(tmp_path, "exit.json", result)), "exit code 0 differs from 2")
    result["status"] = "FAIL"
    result["exit_code"] = 2
    red(gate(save(tmp_path, "status.json", result)), "result status FAIL differs from UNKNOWN")


def test_a_shared_rule_is_checked(tmp_path: Path) -> None:
    frame = system_frame(tmp_path)
    frame["system"]["parts"][1]["rules"].append(RULE)  # type: ignore[index]
    red(gate(save(tmp_path, "shared.json", frame)), "shell: rule", "UNKNOWN")


def test_a_violation_without_a_rule_is_red(tmp_path: Path) -> None:
    frame = system_frame(tmp_path)
    frame["violations"] = {"MISSING": 1}
    red(gate(save(tmp_path, "missing.json", frame)), "violations names rule MISSING")
