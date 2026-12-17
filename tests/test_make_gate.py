# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Executed checks of the Make and CI wrappers: aggregates, cleanup and test ownership."""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path
from textwrap import dedent

import pytest
from timeout_support import run_bounded

from tools.areas import AREAS, area_of
from tools.ci_failure_collection import report

ROOT = Path(__file__).parents[1]


@pytest.mark.parametrize(
    ("output", "status", "expected"),
    [
        ("error: compilation failed", 101, None),
        ("", 0, "indexing_slicing: 0"),
        ("src/lib.rs:1: warning: test", 0, "indexing_slicing: 1"),
    ],
)
def test_native_report_keeps_clippy_status(
    tmp_path: Path, output: str, status: int, expected: str | None
) -> None:
    cargo = tmp_path / "cargo"
    cargo.write_text(f"#!/bin/sh\nprintf '%s\\n' '{output}'\nexit {status}\n")
    cargo.chmod(0o755)
    env = os.environ | {"PATH": f"{tmp_path}{os.pathsep}{os.environ['PATH']}"}
    result = subprocess.run(
        ["make", "native-report"], cwd=ROOT, env=env, text=True, capture_output=True, check=False
    )
    if expected is None:
        assert result.returncode != 0
        assert "error: compilation failed" in result.stderr
        assert "indexing_slicing: 0" not in result.stdout
    else:
        assert result.returncode == 0
        assert expected in result.stdout


def _jobs(workflow: str) -> dict[str, str]:
    text = (ROOT / ".github/workflows" / workflow).read_text()
    parts = re.split(r"^  ([\w-]+):\n", text.split("\njobs:\n", 1)[1], flags=re.MULTILINE)
    return dict(zip(parts[1::2], parts[2::2], strict=True))


def test_workflow_inventory_has_only_the_reviewed_triggers() -> None:
    expected = {
        "area-checks.yml": {"workflow_call"},
        "ci.yml": {"push", "workflow_dispatch"},
        "full-verification.yml": {"schedule", "workflow_call", "workflow_dispatch"},
        "native-wheels.yml": {"workflow_call"},
        "pr-gate.yml": {"pull_request", "workflow_dispatch"},
        "release.yml": {"push", "release"},
    }
    found = {}
    for path in (ROOT / ".github/workflows").iterdir():
        if path.suffix not in {".yml", ".yaml"}:
            continue
        on = re.search(r"^on:\n((?: +[^\n]+\n)+)", path.read_text(), re.MULTILINE)
        assert on is not None, path.name
        found[path.name] = set(re.findall(r"^  (\w+):", on[1], re.MULTILINE))
        if path.name == "release.yml":
            assert "    tags:\n" in on[1] and "    branches:" not in on[1]
    assert found == expected


def _group(block: str, indent: str) -> tuple[str, str] | None:
    found = re.search(
        rf"^{indent}concurrency:\n{indent}  group: (.+)\n{indent}  cancel-in-progress: (.+)\n",
        block,
        re.MULTILINE,
    )
    return (found[1], found[2]) if found else None


def test_each_workflow_follows_the_concurrency_standard() -> None:
    """AD-4402: one run of each type for each ref; only the two owner exceptions finish."""
    found = {}
    for path in sorted((ROOT / ".github/workflows").glob("*.yml")):
        head = path.read_text().split("\njobs:\n", 1)[0]
        jobs = {job: _group(body, "    ") for job, body in _jobs(path.name).items()}
        found[path.name] = (_group(head, ""), {job: group for job, group in jobs.items() if group})
    run = "${{ github.workflow }}-${{ github.ref }}-${{ github.event_name }}"
    ci_jobs = {
        job: (f"{run}-{job}", "true") for job in ("lint", "area-checks", "native-wheels", "check")
    }
    ci_jobs["publish-main-build"] = ("main-build-publish-${{ github.ref }}", "false")
    assert set(_jobs("ci.yml")) == set(ci_jobs)
    assert found == {
        "area-checks.yml": (None, {}),
        "ci.yml": (None, ci_jobs),
        # The literal name: a called workflow sees the name of its caller in `github.workflow`.
        "full-verification.yml": (
            ("full-verification-${{ github.ref }}-${{ github.event_name }}", "true"),
            {},
        ),
        "native-wheels.yml": (None, {}),
        "pr-gate.yml": (
            (
                "${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}"
                "-${{ github.event_name }}",
                "true",
            ),
            {},
        ),
        "release.yml": (
            (run, "${{ github.event_name == 'push' }}"),
            {},
        ),
    }
    # A group without the ref lets runs of other branches replace each other (main runs
    # 50051319383, 50057809027 and 50059448234 were replaced by dispatches of a feature branch).
    groups = [
        g for head, jobs in found.values() for g in ([head] if head else []) + list(jobs.values())
    ]
    assert groups and all("github.ref" in group for group, _ in groups)
    # A run of another event never cancels this run: a dispatch on main cancelled the wheels of a
    # push (review of #2858). Only the publisher group, without cancel, spans the events.
    assert all("github.event_name" in group for group, cancel in groups if cancel != "false")
    # The protected publications need the build of their own run, so a cancelled build skips them.
    assert "    needs: native-wheels\n" in _jobs("ci.yml")["publish-main-build"]
    assert "if: github.event_name == 'release'" in _jobs("release.yml")["publish"]


def test_pr_and_manual_runs_keep_their_base_commit() -> None:
    gate = (ROOT / ".github/workflows/pr-gate.yml").read_text()
    areas = (ROOT / ".github/workflows/area-checks.yml").read_text()
    assert gate.count("github.event.pull_request.base.sha || inputs.base") == 5
    assert "required: true" in gate.split("\npermissions:", 1)[0]
    # The job `native-compiler` (AD-3421) reads the base in four places, as the job `native`
    # does: 12 + 4.
    assert areas.count("inputs.base || github.event.pull_request.base.sha") == 16
    assert "types: [opened, synchronize, reopened]" in gate.split("\npermissions:", 1)[0]
    assert "uses: ./.github/workflows/area-checks.yml" in gate
    assert "base: ${{ github.event.pull_request.base.sha || inputs.base }}" in gate


def test_failure_collection_lists_all_jobs_and_tests(tmp_path: Path) -> None:
    (tmp_path / "fast.xml").write_text(
        '<testsuite><testcase classname="a" name="one"><failure/></testcase>'
        '<testcase classname="b" name="two"><error/></testcase></testsuite>'
    )
    (tmp_path / "check.log").write_text(
        "test crate::three ... FAILED\nmake[1]: *** [native-fmt] Error 1\n"
    )
    jobs = [
        {
            "name": "first",
            "conclusion": "failure",
            "steps": [
                {"name": "lint", "conclusion": "failure"},
                {"name": "types", "conclusion": "failure"},
            ],
        },
        {"name": "second", "conclusion": "failure", "steps": []},
    ]
    text = report(jobs, tmp_path)
    for name in (
        "first",
        "second",
        "lint",
        "types",
        "a::one",
        "b::two",
        "crate::three",
        "native-fmt",
    ):
        assert name in text


def test_native_checks_keep_going_after_failure(tmp_path: Path) -> None:
    override = tmp_path / "override.mk"
    targets = (
        "native-fmt",
        "native-driver-fmt",
        "native-clippy",
        "native-clippy-min",
        "native-clippy-features",
        "native-deny",
        "native-test",
    )
    override.write_text(
        "\n".join(
            f"{target}: ; @echo {target} >> {tmp_path}/ran"
            + ("; false" if target == targets[0] else "")
            for target in targets
        )
        + "\n"
    )
    result = subprocess.run(
        [
            "make",
            "-f",
            str(ROOT / "Makefile"),
            "-f",
            str(override),
            "native-check",
            f"MAKE=make -f {ROOT / 'Makefile'} -f {override}",
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
        timeout=15,
    )
    assert result.returncode != 0
    assert (tmp_path / "ran").read_text().splitlines() == list(targets)


@pytest.mark.parametrize(
    ("workflow", "aggregate"),
    [("ci.yml", "check"), ("full-verification.yml", "verified")],
)
def test_each_aggregate_needs_every_job_and_fails_closed(workflow: str, aggregate: str) -> None:
    jobs = _jobs(workflow)
    body = jobs[aggregate]
    assert "if: always()" in body
    needs = re.search(r"needs: \[(.+)\]|needs:\n((?:      - .+\n)+)", body)
    assert needs is not None
    listed = re.findall(r"\w[\w-]*", needs[1] or needs[2])
    # AD-4401: the publication of the main build is not a check.
    assert set(listed) == set(jobs) - {aggregate, "publish-main-build"}
    script = dedent(body.split("        run: |\n", 1)[1])
    ok = " ".join(["success"] * (len(listed) - (workflow == "full-verification.yml")))

    def run(
        results: str, scheduled: str = "false", windows: str = "skipped"
    ) -> subprocess.CompletedProcess[str]:
        env = {
            **os.environ,
            "RESULTS": results,
            "WINDOWS_SCHEDULED": scheduled,
            "WINDOWS_RESULT": windows,
        }
        return subprocess.run(
            ["bash", "-eu", "-c", script], env=env, capture_output=True, text=True
        )

    assert run(ok).returncode == 0
    if workflow == "full-verification.yml":
        assert run(ok, "true", "success").returncode == 0
        assert run(ok, "true", "skipped").returncode != 0
        assert run(ok, "true", "failure").returncode != 0
        assert run(ok, "false", "success").returncode != 0
    assert run("").returncode != 0
    # AD-736: the message names what happened; a cancelled run is not called a failure.
    results = {
        bad: run(ok.replace("success", bad, 1)) for bad in ("failure", "cancelled", "skipped")
    }
    assert all(done.returncode != 0 for done in results.values())
    assert "cancelled" in results["cancelled"].stderr
    assert "failed" not in results["cancelled"].stderr
    assert "skipped" in results["skipped"].stderr
    assert "failed" in results["failure"].stderr


def test_ci_cleanup_preserves_test_evidence(tmp_path: Path) -> None:
    output = tmp_path / "test-artifacts/validation-system"
    output.mkdir(parents=True)
    (output / "result.json").write_text("previous result")
    browser = tmp_path / "test-artifacts/validation"
    browser.mkdir()
    (browser / "studio-ui.json").write_text("previous result")
    evidence = tmp_path / "test-artifacts/pytest/results.xml"
    evidence.parent.mkdir()
    evidence.write_text("keep")
    run = run_bounded(
        ["make", "-f", str(ROOT / "Makefile"), "ci-artifacts-clean"],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert run.returncode == 0, run.stderr
    assert not output.exists()
    assert not browser.exists()
    assert evidence.read_text() == "keep"


def _collected(
    *arguments: str, path: str | None = None
) -> tuple[subprocess.CompletedProcess[str], list[str]]:
    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "pytest",
            "--collect-only",
            "-q",
            "-p",
            "no:cacheprovider",
            *arguments,
        ],
        cwd=ROOT,
        env=os.environ if path is None else {**os.environ, "PYTHONPATH": path},
        capture_output=True,
        text=True,
        timeout=60,
    )
    return result, [line for line in result.stdout.splitlines() if "::" in line]


def test_every_test_file_belongs_to_one_area_and_ci_runs_every_area() -> None:
    files = sorted(path.name for path in (ROOT / "tests").rglob("test_*.py"))
    assert [name for name in files if area_of(name) is None] == []
    for workflow in ("area-checks.yml", "full-verification.yml"):
        text = (ROOT / ".github/workflows" / workflow).read_text()
        listed = re.search(r"\n        area:\n((?:          - .+\n)+)", text)
        assert listed is not None, workflow
        assert [line.split("- ", 1)[1].strip('"') for line in listed[1].splitlines()] == list(AREAS)


def test_an_area_selects_only_its_files_and_fails_closed_when_empty() -> None:
    result, selected = _collected(
        "--area=reports", "tests/test_explorer_verification_query.py", "tests/test_skill.py"
    )
    assert result.returncode == 0, result.stdout + result.stderr
    assert selected and all(
        test.startswith("tests/test_explorer_verification_query.py::") for test in selected
    )
    result, _ = _collected("--area=CLI and core", "tests/test_skill.py")
    assert result.returncode == pytest.ExitCode.USAGE_ERROR, result.stdout + result.stderr
    assert "selects no tests" in result.stderr
    result, _ = _collected("--area=no such area", "tests/test_skill.py")
    assert result.returncode == pytest.ExitCode.USAGE_ERROR, result.stdout + result.stderr
    assert "is not an area" in result.stderr
