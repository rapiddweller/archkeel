# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""C3: draft PRs run only fast checks and report green/red via Draft checks."""

from __future__ import annotations

import os
import re
import subprocess
from pathlib import Path

import pytest
from test_make_gate import _jobs

ROOT = Path(__file__).parents[1]
DRAFT_EXPR = "github.event_name == 'pull_request' && github.event.pull_request.draft == true"


def _step_script(job_body: str, step_name: str) -> str:
    return job_body.split(f"      - name: {step_name}\n", 1)[1].split("        run: |\n", 1)[1]


def test_pr_gate_triggers_on_ready_for_review_and_guards_draft_jobs() -> None:
    gate = (ROOT / ".github/workflows/pr-gate.yml").read_text()
    head = gate.split("\npermissions:", 1)[0]
    assert "types: [opened, synchronize, reopened, ready_for_review]" in head
    for forbidden in ("labeled", "unlabeled", "edited", "converted_to_draft"):
        assert forbidden not in head
    jobs = _jobs("pr-gate.yml")
    assert "if:" not in jobs["build-core"].split("    steps:", 1)[0]
    assert "if:" not in jobs["base"].split("    steps:", 1)[0]
    assert f"draft_fast_only: ${{{{ {DRAFT_EXPR} }}}}" in jobs["area-checks"]
    assert f"if: ${{{{ !({DRAFT_EXPR}) }}}}" in jobs["wheel-e2e"]
    draft_checks = jobs["draft-checks"]
    assert "needs: [build-core, base, area-checks]" in draft_checks
    assert f"if: ${{{{ !cancelled() && {DRAFT_EXPR} }}}}" in draft_checks.split("    steps:", 1)[0]
    assert "BUILD_CORE_RESULT: ${{ needs.build-core.result }}" in draft_checks
    assert "BASE_RESULT: ${{ needs.base.result }}" in draft_checks
    assert "AREA_CHECKS_RESULT: ${{ needs.area-checks.result }}" in draft_checks
    pr_gate = jobs["pr-gate"]
    assert "needs: [build-core, base, area-checks, wheel-e2e]" in pr_gate
    assert f"if: ${{{{ !cancelled() && !({DRAFT_EXPR}) }}}}" in pr_gate.split("    steps:", 1)[0]
    assert "DRAFT_FAST_ONLY" not in pr_gate


def test_area_checks_skips_only_tests_and_native_compiler_on_draft() -> None:
    areas = (ROOT / ".github/workflows/area-checks.yml").read_text()
    assert re.search(
        r"draft_fast_only:.*?\n\s+type: boolean\n\s+default: false\b", areas, re.DOTALL
    )
    jobs = _jobs("area-checks.yml")
    assert "if: ${{ !inputs.draft_fast_only }}" in jobs["tests"].split("    steps:", 1)[0]
    assert "if: ${{ !inputs.draft_fast_only }}" in jobs["native-compiler"].split("    steps:", 1)[0]
    assert "if:" not in jobs["native"].split("    steps:", 1)[0]
    assert "draft_fast_only" not in _jobs("ci.yml")["area-checks"]


@pytest.mark.parametrize(
    ("build_core", "base", "area_checks", "code", "needle"),
    [
        ("success", "success", "success", 0, ""),
        ("failure", "success", "success", 1, "build-core"),
        ("success", "failure", "success", 1, "base"),
        ("success", "success", "failure", 1, "area-checks"),
        ("success", "success", "cancelled", 1, "area-checks"),
        ("success", "success", "skipped", 1, "area-checks"),
        ("success", "", "success", 1, "base"),
    ],
)
def test_draft_checks_passes_when_fast_checks_pass_and_fails_otherwise(
    build_core: str, base: str, area_checks: str, code: int, needle: str
) -> None:
    script = _step_script(_jobs("pr-gate.yml")["draft-checks"], "Require draft fast checks")
    env = {
        **os.environ,
        "BUILD_CORE_RESULT": build_core,
        "BASE_RESULT": base,
        "AREA_CHECKS_RESULT": area_checks,
    }
    done = subprocess.run(["bash", "-c", script], env=env, capture_output=True, text=True)
    assert done.returncode == code, (done.stdout, done.stderr)
    if needle:
        assert needle in done.stderr


@pytest.mark.parametrize(
    ("results", "code"),
    [
        ("success success success success", 0),
        ("success success success skipped", 1),
        ("success failure success success", 1),
        ("", 1),
    ],
)
def test_pr_gate_requires_every_job_on_ready_runs(results: str, code: int) -> None:
    script = _step_script(_jobs("pr-gate.yml")["pr-gate"], "Require every check")
    done = subprocess.run(
        ["bash", "-c", script],
        env={**os.environ, "RESULTS": results},
        capture_output=True,
        text=True,
    )
    assert done.returncode == code, (done.stdout, done.stderr)
