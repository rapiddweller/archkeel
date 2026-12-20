# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Table tests for the declarative CI execution plan (`tools/areas.py`, `tools/select_areas.py`)."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from textwrap import dedent
from typing import Any

import pytest

from tools import select_areas
from tools.areas import AREAS, SHELL_AREAS, STUDIO_AREAS
from tools.select_areas import plan_of_change

ALL_AREAS = list(AREAS)
ENGINE_AREAS = [area for area in AREAS if area != "native impl oracle"]

BASE_PLAN: dict[str, Any] = {
    "need_core": False,
    "run_base": False,
    "run_lint": False,
    "run_studio_check": False,
    "run_areas": False,
    "areas": [],
    "run_changed_tests": False,
    "test_files": [],
    "run_rust_checks": False,
    "run_rust_compiler_tests": False,
    "run_workflow_lint": False,
    "run_wheel_e2e": False,
    "fetch_sources": False,
    "run_draft_gate": False,
    "run_pr_gate": True,
}


def _expect(**overrides: Any) -> dict[str, Any]:
    return {**BASE_PLAN, **overrides}


PLAN_CASES: tuple[tuple[str, list[str], str, bool, dict[str, Any]], ...] = (
    (
        "docs-and-markdown-only-ready",
        ["docs/roadmap.md", "README.md", ".github/AGENTS.md"],
        "pull_request",
        False,
        _expect(),
    ),
    (
        "docs-only-draft",
        ["docs/roadmap.md"],
        "pull_request",
        True,
        _expect(run_draft_gate=True, run_pr_gate=False),
    ),
    (
        "empty-diff-runs-always",
        [],
        "workflow_dispatch",
        False,
        _expect(need_core=True, run_base=True),
    ),
    (
        "changed-test-files-only",
        ["tests/test_make_gate.py", "tests/test_area_selection.py"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_changed_tests=True,
            test_files=["tests/test_area_selection.py", "tests/test_make_gate.py"],
        ),
    ),
    (
        "deleted-test-falls-back-to-its-area",
        ["tests/test_cli_deleted_nonexistent.py"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_areas=True,
            areas=["CLI and core"],
        ),
    ),
    (
        "shared-test-helpers",
        ["tests/conftest.py", "tests/core_support.py", "tests/python_site_plants.py"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_areas=True,
            areas=ALL_AREAS,
        ),
    ),
    (
        "python-shell",
        ["src/archkeel/cli/main.py", "tests/test_cli_help.py"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_areas=True,
            areas=list(SHELL_AREAS),
        ),
    ),
    (
        "studio-ui",
        ["src/studio/src/main.tsx"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_studio_check=True,
            run_areas=True,
            areas=list(STUDIO_AREAS),
        ),
    ),
    (
        "engine-production",
        ["src/engine/core/src/main.rs"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_areas=True,
            areas=ENGINE_AREAS,
            run_rust_checks=True,
            run_rust_compiler_tests=True,
            fetch_sources=True,
        ),
    ),
    (
        "engine-draft-pr-runs-fast-checks-only",
        ["src/engine/core/src/main.rs"],
        "pull_request",
        True,
        _expect(
            need_core=True,
            run_base=True,
            run_rust_checks=True,
            run_draft_gate=True,
            run_pr_gate=False,
        ),
    ),
    (
        "cargo-lock-and-toolchain",
        ["src/engine/Cargo.lock", "src/engine/rust-toolchain.toml"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_areas=True,
            areas=ALL_AREAS,
            run_rust_checks=True,
            run_rust_compiler_tests=True,
            fetch_sources=True,
        ),
    ),
    (
        "github-and-makefile",
        [".github/workflows/check.yml", "Makefile"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_workflow_lint=True,
        ),
    ),
    (
        "merge-group-runs-everything",
        ["docs/roadmap.md"],
        "merge_group",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_studio_check=True,
            run_areas=True,
            areas=ALL_AREAS,
            run_rust_checks=True,
            run_rust_compiler_tests=True,
            run_workflow_lint=True,
            run_wheel_e2e=True,
            fetch_sources=True,
        ),
    ),
    (
        "unmapped-path-fails-closed",
        ["unknown_dir/mystery.bin"],
        "pull_request",
        False,
        _expect(
            need_core=True,
            run_base=True,
            run_lint=True,
            run_studio_check=True,
            run_areas=True,
            areas=ALL_AREAS,
            run_rust_checks=True,
            run_rust_compiler_tests=True,
            run_workflow_lint=True,
            fetch_sources=True,
        ),
    ),
)


@pytest.mark.parametrize(
    ("paths", "event", "draft", "expected"),
    [(paths, event, draft, expected) for _, paths, event, draft, expected in PLAN_CASES],
    ids=[case_id for case_id, *_ in PLAN_CASES],
)
def test_change_kind_produces_expected_plan(
    paths: list[str], event: str, draft: bool, expected: dict[str, Any]
) -> None:
    assert plan_of_change(paths, event=event, draft=draft) == expected


def test_cli_plan_prints_one_flat_json_object_and_validates_flags(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(select_areas, "changed", lambda base: [".github/workflows/check.yml"])
    assert (
        select_areas.main(["--plan", "origin/main", "--event", "pull_request", "--draft", "false"])
        == 0
    )
    out = capsys.readouterr().out.splitlines()
    assert len(out) == 1
    parsed = json.loads(out[0])
    assert set(parsed) == set(BASE_PLAN)
    assert parsed["run_workflow_lint"] is True and parsed["run_base"] is True

    # merge_group needs no base diff.
    def _no_diff(base: str) -> list[str]:
        raise AssertionError(base)

    monkeypatch.setattr(select_areas, "changed", _no_diff)
    assert select_areas.main(["--plan", "", "--event", "merge_group", "--draft", "false"]) == 0
    merge_plan = json.loads(capsys.readouterr().out)
    assert merge_plan["run_wheel_e2e"] is True and merge_plan["areas"] == ALL_AREAS

    for bad_args in (
        ["--plan", "base"],
        ["--plan", "base", "--event", "push", "--draft", "false"],
        ["--plan", "base", "--event", "pull_request", "--draft", "maybe"],
        ["--plan", "", "--event", "pull_request", "--draft", "false"],
    ):
        with pytest.raises(ValueError):
            select_areas.main(bad_args)


ROOT = Path(__file__).parents[1]


def _extract_run_block(workflow_rel: str, step_name: str) -> str:
    text = (ROOT / workflow_rel).read_text(encoding="utf-8")
    after = text.split(f"- name: {step_name}\n", 1)[1].split("run: |\n", 1)[1]
    indent = len(after) - len(after.lstrip(" "))
    lines: list[str] = []
    for line in after.splitlines():
        if line.strip() and not line.startswith(" " * indent):
            break
        lines.append(line[indent:] if line.strip() else "")
    return dedent("\n".join(lines)).strip() + "\n"


@pytest.mark.parametrize(
    ("env_overrides", "expected_code", "expected_err"),
    [
        ({}, 0, ""),
        (
            {
                "EXP_BUILD": "true",
                "RES_BUILD": "success",
                "EXP_STATIC": "true",
                "RES_STATIC": "success",
                "EXP_TESTS": "true",
                "RES_TESTS": "success",
                "EXP_WHEELS": "true",
                "RES_WHEELS": "success",
            },
            0,
            "",
        ),
        ({"EXP_WHEELS": "true", "RES_WHEELS": "skipped"}, 1, "skipped unexpectedly"),
        ({"EXP_TESTS": "true", "RES_TESTS": "cancelled"}, 1, "was cancelled"),
        ({"EXP_BUILD": "true", "RES_BUILD": "failure"}, 1, "failed: failure"),
        ({"PLAN_RESULT": "failure", "EXP_BUILD": ""}, 1, "Plan job did not succeed"),
        ({"EXP_PR_GATE": ""}, 1, "Missing or false run_pr_gate flag"),
        ({"EXP_BUILD": ""}, 1, "Missing plan flag"),
        ({"EXP_STATIC": "false", "RES_STATIC": "failure"}, 1, "unexpected status"),
    ],
)
def test_check_pr_gate_rejects_failed_cancelled_and_unexpectedly_skipped_jobs(
    env_overrides: dict[str, str], expected_code: int, expected_err: str
) -> None:
    check_text = (ROOT / ".github/workflows/check.yml").read_text(encoding="utf-8")
    gate_header = check_text.split("\n  gate:\n", 1)[1].split("    steps:\n", 1)[0]
    assert "if: ${{ !cancelled() && needs.plan.outputs.run_draft_gate != 'true' }}" in gate_header
    script = _extract_run_block(".github/workflows/check.yml", "Require all planned checks")
    base_env = {
        **os.environ,
        "PLAN_RESULT": "success",
        "EXP_PR_GATE": "true",
        "EXP_BUILD": "false",
        "RES_BUILD": "skipped",
        "EXP_STATIC": "false",
        "RES_STATIC": "skipped",
        "EXP_TESTS": "false",
        "RES_TESTS": "skipped",
        "EXP_WHEELS": "false",
        "RES_WHEELS": "skipped",
        **env_overrides,
    }
    done = subprocess.run(["bash", "-c", script], env=base_env, capture_output=True, text=True)
    assert done.returncode == expected_code, (done.stdout, done.stderr)
    if expected_err:
        assert expected_err in done.stderr


@pytest.mark.parametrize(
    "bad_payload",
    [
        "",
        "[]",
        '["/etc/passwd"]',
        '["tests/../tools/areas.py"]',
        '["-k"]',
        '["tests/not_python.txt"]',
        '["tests/test_missing_nonexistent_file.py"]',
    ],
)
def test_changed_tests_step_rejects_unsafe_or_missing_test_files(bad_payload: str) -> None:
    script = _extract_run_block(
        ".github/workflows/_tests.yml", "Validate and run changed test files"
    )
    done = subprocess.run(
        ["bash", "-c", script],
        cwd=ROOT,
        env={**os.environ, "TEST_FILES": bad_payload},
        capture_output=True,
        text=True,
    )
    assert done.returncode != 0


def test_setup_actionlint_fails_loudly_outside_linux_x86_64(tmp_path: Path) -> None:
    script = _extract_run_block(".github/actions/setup/action.yml", "Install pinned actionlint")
    uname = tmp_path / "uname"
    uname.write_text('#!/bin/sh\nif [ "$1" = "-s" ]; then echo Darwin; else echo arm64; fi\n')
    uname.chmod(0o755)
    env = {**os.environ, "PATH": f"{tmp_path}{os.pathsep}{os.environ['PATH']}"}
    done = subprocess.run(["bash", "-c", script], env=env, capture_output=True, text=True)
    assert done.returncode != 0
    assert "requires Linux-x86_64, got Darwin-arm64" in done.stderr
