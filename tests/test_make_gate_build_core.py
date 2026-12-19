# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""C1: workflow checks for building archkeel-core and archkeel-runner-tests once per run."""

from __future__ import annotations

from test_make_gate import _jobs


def test_area_checks_downloads_the_prebuilt_core_and_runner_tests() -> None:
    areas = _jobs("area-checks.yml")["tests"]
    download = areas.split("- name: Download the prebuilt core", 1)[1].split("\n      - name: ", 1)[
        0
    ]
    assert "actions/download-artifact@" in download
    assert "name: ${{ inputs.core_artifact }}" in download
    assert "path: src/engine/target" in download
    assert "if: steps.select.outputs.selected == 'run'" in download
    assert (
        "chmod +x src/engine/target/release/archkeel-core "
        "src/engine/target/release/archkeel-runner-tests" in areas
    )
    assert 'ARCHKEEL_REQUIRE_PREBUILT: "1"' in areas
    assert "Restore the core of main" not in areas
    assert "Restore the Rust build cache" not in areas


def test_build_core_runs_once_and_downstream_jobs_download_it() -> None:
    """C1: pr-gate.yml and ci.yml build archkeel-core once and share it as an artifact."""
    for workflow, consumer, wheel_job, aggregate in (
        ("pr-gate.yml", "base", "wheel-e2e", "pr-gate"),
        ("ci.yml", "lint", "native-wheels", "check"),
    ):
        jobs = _jobs(workflow)
        builder = jobs["build-core"]
        assert "name: prebuilt-core-gate" in builder
        assert "retention-days: 1" in builder
        assert "if-no-files-found: error" in builder
        assert "make runner-tests" in builder
        assert builder.count("key: core-gate-v2-${{") == 2
        assert "key: core-gate-${{" not in builder
        for rel in (
            "src/engine/target/CACHEDIR.TAG",
            "src/engine/target/release/archkeel-core",
            "src/engine/target/release/archkeel-core.tree",
            "src/engine/target/release/archkeel-runner-tests",
        ):
            assert rel in builder, (workflow, rel)
        assert "needs: [build-core]" in jobs[consumer]
        assert "needs: [build-core]" in jobs["area-checks"]
        assert "needs:" not in jobs[wheel_job]
        assert f"needs: [build-core, {consumer}, area-checks, {wheel_job}]" in jobs[aggregate]
        assert "actions/download-artifact@" in jobs[consumer]
        assert "path: src/engine/target" in jobs[consumer]
        assert (
            "chmod +x src/engine/target/release/archkeel-core "
            "src/engine/target/release/archkeel-runner-tests" in jobs[consumer]
        )
        assert 'ARCHKEEL_REQUIRE_PREBUILT: "1"' in jobs[consumer]
        assert "actions/cache/restore@" in jobs[consumer]
        assert "core-gate-" not in jobs[consumer]
        assert "rust-gate-" not in jobs[consumer]
        assert "core_artifact: ${{ needs.build-core.outputs.core_artifact }}" in jobs["area-checks"]
        assert "native_tree: ${{ needs.build-core.outputs.native_tree }}" in jobs["area-checks"]
