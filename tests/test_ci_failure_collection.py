# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The failure collection names each failed job, step and test of an Actions run."""

from __future__ import annotations

from pathlib import Path

from tools.ci_failure_collection import report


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


def test_failure_collection_lists_non_blocking_step_failures_and_omits_clean_jobs(
    tmp_path: Path,
) -> None:
    jobs = [
        {
            "name": "Clean job",
            "conclusion": "success",
            "steps": [{"name": "ok", "conclusion": "success"}],
        },
        {
            "name": "Non-blocking failure",
            "conclusion": "success",
            "steps": [{"name": "failed", "conclusion": "failure"}],
        },
        {
            "name": "Non-blocking cancel",
            "conclusion": "success",
            "steps": [{"name": "cancelled", "conclusion": "cancelled"}],
        },
        {
            "name": "Non-blocking timeout",
            "conclusion": "success",
            "steps": [{"name": "timed out", "conclusion": "timed_out"}],
        },
    ]
    text = report(jobs, tmp_path)
    assert "Clean job" not in text
    assert "- Job `Non-blocking failure`: success (non-blocking)" in text
    assert "  - Step `failed`: failure" in text
    assert "- Job `Non-blocking cancel`: success (non-blocking)" in text
    assert "  - Step `cancelled`: cancelled" in text
    assert "- Job `Non-blocking timeout`: success (non-blocking)" in text
    assert "  - Step `timed out`: timed_out" in text


def test_failure_collection_tells_a_job_without_a_runner_from_a_failed_step(tmp_path: Path) -> None:
    jobs = [
        {"name": "No runner", "conclusion": "cancelled", "steps": []},
        {
            "name": "Time limit",
            "conclusion": "cancelled",
            "steps": [{"name": "run", "conclusion": "cancelled"}],
        },
        {
            "name": "Failed",
            "conclusion": "failure",
            "steps": [{"name": "test", "conclusion": "failure"}],
        },
    ]
    text = report(jobs, tmp_path)
    assert "- Job `No runner`: cancelled: no step ran, because no runner took the job" in text
    assert "- Job `Time limit`: cancelled\n  - Step `run`: cancelled" in text
    assert "- Job `Failed`: failure\n  - Step `test`: failure" in text
