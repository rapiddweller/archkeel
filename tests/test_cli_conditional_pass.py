# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 9: the four results and their fixed aggregation, made by `eval` (rule 13).

The fixture is the TypeScript page of `test_cli_typescript_window_patterns`: one window, which a
contract decision approves or does not approve. Each expectation comes from the model, not from
the frame that the code gives today.
"""

from __future__ import annotations

import json
from pathlib import Path

from test_cli_core_only_scan import command
from test_cli_typescript_window_patterns import (
    ACCEPTANCE,
    SOURCE,
    browser_project,
    entry,
    write_pattern,
)

# From the weakest claim to the strongest finding: a greater result wins.
ORDER = ("PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL")


def document(core: Path, root: Path) -> dict:
    return json.loads(command(core, root, "--json").stdout)


def rows(frame: dict) -> dict[str, str]:
    return {rule: status for rule, (_, status) in frame["rules"].items() if status != "DECLARATION"}


def aggregate(frame: dict) -> str:
    return max(rows(frame).values(), key=ORDER.index)


def approved(core: Path, root: Path) -> dict:
    """Approve the one window of the tree that is already written."""
    before = document(core, root)["frame"]
    write_pattern(root, entry(root, before))
    return document(core, root)


def test_an_approved_window_is_a_conditional_pass_and_the_unapproved_window_is_a_fail(
    release_core: Path, tmp_path: Path
) -> None:
    root = browser_project(tmp_path)
    open_window = document(release_core, root)
    assert open_window["frame"]["rules"][ACCEPTANCE][1] == "FAIL"
    assert open_window["status"] == "FAIL" and open_window["exit_code"] == 1

    closed = approved(release_core, root)
    frame = closed["frame"]
    assert frame["rules"][ACCEPTANCE][1] == "CONDITIONAL_PASS"
    assert [row["kind"] for row in frame["premises"][ACCEPTANCE]] == ["approved_window"]
    # The run takes the strongest result of its rules; the exit code of a conditional pass is 0.
    assert frame["status"] == aggregate(frame)
    row = next(r for r in closed["rule_verdicts"] if r["rule"] == ACCEPTANCE)
    assert row["label"].startswith("CONDITIONAL PASS under premise ")
    if frame["status"] == "CONDITIONAL_PASS":
        assert closed["exit_code"] == 0 and closed["label"].startswith("CONDITIONAL PASS")


def test_one_violation_beside_a_premise_is_a_fail_never_a_conditional_pass(
    release_core: Path, tmp_path: Path
) -> None:
    root = browser_project(tmp_path)
    # `a` imports `b` without a `requires` entry: the rule REQUIRES has one violation.
    (root / SOURCE).write_text("import '../b/t';\nMath.abs(-1);\n")
    closed = approved(release_core, root)
    frame = closed["frame"]
    assert frame["rules"][ACCEPTANCE][1] == "CONDITIONAL_PASS"
    assert frame["rules"]["REQUIRES"][1] == "FAIL"
    assert frame["status"] == "FAIL" == aggregate(frame)
    assert closed["exit_code"] == 1


def test_a_missing_measurement_beside_a_premise_is_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    root = browser_project(tmp_path)
    (root / SOURCE).write_text("import '../b/missing';\nMath.abs(-1);\n")
    closed = approved(release_core, root)
    frame = closed["frame"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert frame["status"] == "UNKNOWN" == aggregate(frame)
    assert closed["exit_code"] == 2
