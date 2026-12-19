# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""C3: draft PRs run only fast checks and never produce a green PR gate."""

from __future__ import annotations

import os
import re
import subprocess
from pathlib import Path

import pytest
from test_make_gate import _jobs

ROOT = Path(__file__).parents[1]
DRAFT_EXPR = "github.event_name == 'pull_request' && github.event.pull_request.draft == true"


def _require_script() -> str:
    workflow = (ROOT / ".github/workflows/pr-gate.yml").read_text()
    return workflow.split("      - name: Require every check\n", 1)[1].split("        run: |\n", 1)[
        1
    ]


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
    pr_gate = jobs["pr-gate"]
    assert "if: ${{ !cancelled() }}" in pr_gate.split("    steps:", 1)[0]
    assert f"DRAFT_FAST_ONLY: ${{{{ {DRAFT_EXPR} }}}}" in pr_gate
    assert "BUILD_CORE_RESULT: ${{ needs.build-core.result }}" in pr_gate
    assert "BASE_RESULT: ${{ needs.base.result }}" in pr_gate
    assert "AREA_CHECKS_RESULT: ${{ needs.area-checks.result }}" in pr_gate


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
    ("draft_fast_only", "results", "build_core", "base", "area_checks", "code", "needle"),
    [
        (
            "true",
            "success success success skipped",
            "success",
            "success",
            "success",
            1,
            "Draft PR ran fast checks only",
        ),
        (
            "true",
            "success success success success",
            "success",
            "success",
            "success",
            1,
            "Draft PR ran fast checks only",
        ),
        (
            "true",
            "failure success success skipped",
            "failure",
            "success",
            "success",
            1,
            "build-core",
        ),
        (
            "true",
            "success failure success skipped",
            "success",
            "failure",
            "success",
            1,
            "base",
        ),
        (
            "true",
            "success success failure skipped",
            "success",
            "success",
            "failure",
            1,
            "area-checks",
        ),
        (
            "true",
            "success success skipped skipped",
            "success",
            "success",
            "skipped",
            1,
            "area-checks",
        ),
        (
            "true",
            "success success success skipped",
            "success",
            "",
            "success",
            1,
            "base",
        ),
        ("false", "success success success success", "success", "success", "success", 0, ""),
        (
            "false",
            "success success success skipped",
            "success",
            "success",
            "success",
            1,
            "skipped",
        ),
        ("", "success success success success", "success", "success", "success", 0, ""),
    ],
)
def test_pr_gate_draft_run_never_passes_and_checks_fast_jobs(
    draft_fast_only: str,
    results: str,
    build_core: str,
    base: str,
    area_checks: str,
    code: int,
    needle: str,
) -> None:
    env = {
        **os.environ,
        "RESULTS": results,
        "BUILD_CORE_RESULT": build_core,
        "BASE_RESULT": base,
        "AREA_CHECKS_RESULT": area_checks,
    }
    if draft_fast_only:
        env["DRAFT_FAST_ONLY"] = draft_fast_only
    else:
        env.pop("DRAFT_FAST_ONLY", None)
    done = subprocess.run(
        ["bash", "-c", _require_script()],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == code, (done.stdout, done.stderr)
    if needle:
        assert needle in done.stderr
