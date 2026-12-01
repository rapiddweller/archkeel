# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 9: the four results and their fixed aggregation, made by `eval` (rule 13).

The fixture is the user-code site of `test_cli_python_user_code_site`: one `eval` window that a
contract entry approves. The approval and the refusal of the same window are in that file (the
cases `agent` and `missing`). Here a premise stands beside a violation and beside a missing input.
Each expectation comes from the model, not from the frame that the code gives today.
"""

from __future__ import annotations

from pathlib import Path

from test_cli_native_python_imports import rows, verdict
from test_cli_python_trojan_horse_reach import with_statement
from test_cli_python_user_code_site import PREMISE, RECORD, site, stamp, stated

PATH = "src/app/service/model.py"
ACCEPTANCE = "WINDOWS-ACCEPTED"
# From the weakest claim to the strongest finding: a greater result wins (AD-2260 rule 9).
ORDER = ("PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL")


def approved(core: Path, tmp_path: Path, page: str) -> Path:
    """A project whose one `eval` window is approved by a current contract entry."""
    files = {PATH: site(", {}"), "src/app/client/page.py": page}
    anchor = RECORD | {"trojan_horse": "eval", "user_code": False, "loads": [], "scope": "run"}
    found = with_statement(core, tmp_path / "anchor", files, anchor, version="3.23.0")
    decision = {
        "premise_id": PREMISE["id"],
        # A person approves: the architect decides, and the agent only drafts the entry.
        "authored_by": "agent",
        "decided_by": "architect",
        "approved_by": "Project architect",
    }
    entry = RECORD | {
        "trojan_horse": "eval",
        "scope": found["scope"],
        "statement": found["statement"],
        **decision,
        "path": PATH,
    }
    premise = dict(PREMISE)
    stamp(entry, premise)
    root = tmp_path / "project"
    stated(root, files, [entry], [premise], version="3.24.0")
    return root


def aggregate(frame: dict) -> str:
    found = (status for _, status in frame["rules"].values() if status != "DECLARATION")
    return max(found, key=ORDER.index)


def test_an_approved_window_alone_is_a_conditional_pass(release_core: Path, tmp_path: Path) -> None:
    root = approved(release_core, tmp_path, "import app.service.model as model\n")
    result = verdict(release_core, root)
    frame = result["frame"]
    assert rows(result)[ACCEPTANCE] == "CONDITIONAL_PASS"
    assert [row["kind"] for row in frame["premises"][ACCEPTANCE]] == ["approved_window"]
    assert frame["status"] == aggregate(frame) == "CONDITIONAL_PASS"
    assert (result["status"], result["exit_code"]) == ("CONDITIONAL_PASS", 0)


def test_one_violation_beside_a_premise_is_a_fail_never_a_conditional_pass(
    release_core: Path, tmp_path: Path
) -> None:
    page = "import app.service.model as model\nimport app.service.secret\n"
    result = verdict(release_core, approved(release_core, tmp_path, page))
    frame = result["frame"]
    assert rows(result)[ACCEPTANCE] == "CONDITIONAL_PASS"
    assert frame["premises"][ACCEPTANCE][0]["kind"] == "approved_window"
    assert rows(result)["CLIENT-NO-SECRET"] == "FAIL"
    assert "CLIENT-NO-SECRET" not in frame.get("premises", {})
    assert frame["status"] == aggregate(frame) == "FAIL"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_a_missing_measurement_beside_a_premise_is_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    page = "import app.service.model as model\nimport app.missing\n"
    result = verdict(release_core, approved(release_core, tmp_path, page))
    frame = result["frame"]
    assert rows(result)[ACCEPTANCE] == "CONDITIONAL_PASS"
    assert frame["premises"][ACCEPTANCE][0]["kind"] == "approved_window"
    assert rows(result)["CLIENT-NO-SECRET"] == "UNKNOWN"
    assert "CLIENT-NO-SECRET" not in frame.get("premises", {})
    assert frame["status"] == aggregate(frame) == "UNKNOWN"
    assert (result["status"], result["exit_code"]) == ("UNKNOWN", 2)
