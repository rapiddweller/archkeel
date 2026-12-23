# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""C1: workflow checks for building archkeel-core and archkeel-runner-tests once per run."""

from __future__ import annotations

from test_make_gate import _jobs

CHMOD = (
    "chmod +x src/engine/target/release/archkeel-core "
    "src/engine/target/release/archkeel-runner-tests"
)


def test_the_reusable_tests_download_the_prebuilt_core_and_runner_tests() -> None:
    for job in ("base", "areas", "changed-tests"):
        body = _jobs("_tests.yml")[job]
        download = body.split("- name: Download prebuilt core", 1)[1].split("\n      - name: ", 1)[
            0
        ]
        assert "actions/download-artifact@" in download, job
        assert "if: inputs.has_core" in download, job
        assert "name: prebuilt-core-gate, path: src/engine/target" in download, job
        assert CHMOD in body, job
        assert "core-gate-" not in body and "rust-deps-" not in body, job


def test_build_core_runs_once_and_downstream_jobs_download_it() -> None:
    """C1: check.yml and ci.yml build archkeel-core once and share it as an artifact."""
    for workflow, builder_job, tests_needs in (
        ("check.yml", "build", "needs: [plan, build]"),
        ("ci.yml", "build-core", "needs: [build-core]"),
    ):
        jobs = _jobs(workflow)
        builder = jobs[builder_job]
        assert "name: prebuilt-core-gate" in builder
        assert "retention-days: 1" in builder
        assert "if-no-files-found: error" in builder
        assert "make runner-tests" in builder
        assert builder.count("key: core-gate-v2-${{") == 2
        for rel in (
            "src/engine/target/CACHEDIR.TAG",
            "src/engine/target/release/archkeel-core",
            "src/engine/target/release/archkeel-core.tree",
            "src/engine/target/release/archkeel-runner-tests",
        ):
            assert rel in builder, (workflow, rel)
        tests = jobs["tests"]
        assert tests_needs in tests and "has_core: true" in tests, workflow
        assert f"native_tree: ${{{{ needs.{builder_job}.outputs.native_tree }}}}" in tests
    ci = _jobs("ci.yml")
    assert "needs: [build-core]" in ci["lint"] and CHMOD in ci["lint"]
    assert "needs:" not in ci["native-wheels"]
    assert "needs: [build-core, lint, tests, native-wheels]" in ci["check"]


def test_main_fills_the_rust_cache_that_the_pr_build_restores() -> None:
    builder = _jobs("ci.yml")["build-core"]
    assert "rust-deps-v1-${{ runner.os }}-" in builder and "rust-gate-" not in builder
    assert "rust-deps-v1-${{ runner.os }}-\n" in _jobs("check.yml")["build"]
