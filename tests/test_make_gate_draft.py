# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""C3: draft PRs run only the planned fast checks and report green or red via Draft checks."""

from __future__ import annotations

import os
import subprocess

import pytest
from test_make_gate import _jobs


def _step_script(job_body: str, step_name: str) -> str:
    return job_body.split(f"      - name: {step_name}\n", 1)[1].split("        run: |\n", 1)[1]


def test_draft_checks_and_pr_gate_exclude_each_other() -> None:
    jobs = _jobs("check.yml")
    draft = jobs["draft-checks"].split("    steps:", 1)[0]
    assert "needs: [plan, build, static, tests]" in draft
    assert "if: ${{ !cancelled() && needs.plan.outputs.run_draft_gate == 'true' }}" in draft
    gate = jobs["gate"].split("    steps:", 1)[0]
    assert "github.event_name == 'workflow_dispatch' && 'Manual check' || 'PR gate'" in gate
    assert "needs: [plan, build, static, tests, wheels]" in gate
    assert "if: ${{ !cancelled() && needs.plan.outputs.run_draft_gate != 'true' }}" in gate


@pytest.mark.parametrize(
    ("plan", "build", "static", "tests", "code"),
    [
        ("success", ("true", "success"), ("true", "success"), ("true", "success"), 0),
        ("success", ("true", "success"), ("false", "skipped"), ("true", "success"), 0),
        ("failure", ("true", "success"), ("true", "success"), ("true", "success"), 1),
        ("success", ("true", "failure"), ("true", "success"), ("true", "success"), 1),
        ("success", ("true", "success"), ("true", "cancelled"), ("true", "success"), 1),
        ("success", ("true", "success"), ("true", "success"), ("true", "skipped"), 1),
        ("success", ("true", "success"), ("false", "success"), ("true", "success"), 1),
        ("success", ("", "success"), ("true", "success"), ("true", "success"), 1),
    ],
)
def test_draft_checks_pass_only_when_every_planned_fast_check_passes(
    plan: str, build: tuple[str, str], static: tuple[str, str], tests: tuple[str, str], code: int
) -> None:
    script = _step_script(_jobs("check.yml")["draft-checks"], "Require planned draft fast checks")
    env = {
        **os.environ,
        "PLAN_RESULT": plan,
        "EXP_BUILD": build[0],
        "RES_BUILD": build[1],
        "EXP_STATIC": static[0],
        "RES_STATIC": static[1],
        "EXP_TESTS": tests[0],
        "RES_TESTS": tests[1],
    }
    done = subprocess.run(["bash", "-c", script], env=env, capture_output=True, text=True)
    assert done.returncode == code, (done.stdout, done.stderr)
