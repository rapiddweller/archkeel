# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Executed checks of the Make and CI wrappers: aggregates, cleanup and test ownership."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from textwrap import dedent

import pytest
from timeout_support import run_bounded

from tools.areas import AREAS, area_of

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


def _group(block: str, indent: str) -> tuple[str, str] | None:
    found = re.search(
        rf"^{indent}concurrency:\n{indent}  group: (.+)\n{indent}  cancel-in-progress: (.+)\n",
        block,
        re.MULTILINE,
    )
    return (found[1], found[2]) if found else None


def test_every_concurrency_group_follows_the_standard() -> None:
    """AD-4402 as properties of whatever workflow files exist; no list of file names (AD-1251)."""
    for path in sorted((ROOT / ".github/workflows").glob("*.y*ml")):
        text = path.read_text()
        head = text.split("\njobs:\n", 1)[0]
        # AD-4440: `always()` keeps a job or step of a cancelled run alive; CI #3077 stayed open
        # until its aggregate got a runner. A cancelled run must end at once.
        assert "always()" not in text, path.name
        top = _group(head, "")
        jobs = _jobs(path.name)
        own = {job: _group(body, "    ") for job, body in jobs.items()}
        if "  workflow_run:" in head:
            # A skipped or refused run must not displace a waiting publication.
            assert top is None
            assert own == {
                "validate": None,
                "publish": ("main-build-publish-${{ github.ref }}", "false"),
                "quickstart": None,
            }
        elif re.search(r"^  (push|pull_request|workflow_dispatch|schedule):", head, re.MULTILINE):
            assert top is not None, path.name
            assert all(v is None for j, v in own.items() if not j.startswith("publish")), path.name
            group, cancel = top
            # Without the ref, runs of other branches replace each other (main runs 50051319383,
            # 50057809027 and 50059448234). Without the event, a dispatch cancels a push run.
            assert "github.ref" in group, (path.name, group)
            assert "github.event_name" in group, (path.name, group)
            has_publish = any(job.startswith("publish") for job in jobs)
            expected = (
                "${{ github.event_name != 'release' }}"
                if "  release:" in head
                else "false"
                if has_publish
                else "true"
            )
            assert cancel == expected, path.name
        else:
            assert top is None and not any(own.values()), path.name
        if top and re.search(r"^  workflow_call:", head, re.MULTILINE):
            # A called workflow sees the name of its caller in `github.workflow`.
            assert "github.workflow" not in top[0], path.name
        for job, body in jobs.items():
            if not job.startswith("publish"):
                continue
            # A publication never cancels: no group of its own and no workflow group cancels it.
            pub = own[job]
            assert pub is None or (pub[1] == "false" and "github.ref" in pub[0]), (path.name, job)
            assert "always()" not in body and "cancelled()" not in body, (path.name, job)
            if top is None or top[1] == "false":
                continue
            excluded = re.fullmatch(r"\$\{\{ github\.event_name != '(\w+)' \}\}", top[1])
            event = re.search(r"if: github\.event_name == '(\w+)'", body)
            assert excluded and event and event[1] == excluded[1], (path.name, job)


def test_main_build_uses_only_the_validated_push_run() -> None:
    jobs = _jobs("main-build.yml")
    validate = jobs["validate"]
    assert "github.event.workflow_run.conclusion == 'success'" in validate
    assert "github.event.workflow_run.event == 'push'" in validate
    assert "github.ref == 'refs/heads/main'" in validate
    assert "contents: write" not in validate
    publish = jobs["publish"]
    assert "needs: validate" in publish
    assert "run-id: ${{ needs.validate.outputs.run_id }}" in publish
    assert "BUILD_RUN_ID: ${{ needs.validate.outputs.run_id }}" in publish
    assert "BUILD_SHA: ${{ needs.validate.outputs.sha }}" in publish


def test_quickstart_reads_the_published_version_without_write_access() -> None:
    jobs = _jobs("main-build.yml")
    assert "version: ${{ steps.promoted.outputs.version }}" in jobs["publish"]
    quickstart = jobs["quickstart"]
    assert "needs: publish" in quickstart
    assert "MAIN_VERSION: ${{ needs.publish.outputs.version }}" in quickstart
    assert "contents: read" in quickstart and ": write" not in quickstart
    assert "persist-credentials: false" in quickstart


def test_pr_and_manual_runs_keep_their_base_commit() -> None:
    head = (ROOT / ".github/workflows/check.yml").read_text().split("\npermissions:", 1)[0]
    assert "required: true" in head
    assert "types: [opened, synchronize, reopened, ready_for_review]" in head
    for forbidden in ("labeled", "unlabeled", "edited", "converted_to_draft"):
        assert forbidden not in head
    plan = _jobs("check.yml")["plan"]
    assert "PR_BASE: ${{ github.event.pull_request.base.sha }}" in plan
    assert "INPUT_BASE: ${{ inputs.base }}" in plan
    assert 'python3 -m tools.select_areas --plan "$base"' in plan


def test_native_wheels_omits_windows_while_2911_is_open() -> None:
    wheels = (ROOT / ".github/workflows/_wheels.yml").read_text()
    assert "native-wheel-windows" not in wheels
    assert "allow_windows_failure" not in wheels
    pr_gate = (ROOT / ".github/workflows/check.yml").read_text()
    assert "windows-native" not in pr_gate
    full = (ROOT / ".github/workflows/full-verification.yml").read_text()
    assert "windows-cache" not in full


def test_native_wheels_allows_macos_x86_64_failure_only_on_non_release_callers() -> None:
    wheels = (ROOT / ".github/workflows/_wheels.yml").read_text()
    assert "allow_macos_x86_64_failure:" in wheels
    assert (
        "continue-on-error: ${{ matrix.artifact == 'macos-x86_64' "
        "&& inputs.allow_macos_x86_64_failure }}" in wheels
    )
    ci = (ROOT / ".github/workflows/ci.yml").read_text()
    assert "scope: main" in ci and "allow_macos_x86_64_failure" not in ci
    full = (ROOT / ".github/workflows/full-verification.yml").read_text()
    # Full runs only by schedule and dispatch, so it always allows the macOS x86_64 failure.
    assert "allow_macos_x86_64_failure: true" in full and "workflow_call" not in full
    expr = (
        "github.event_name == 'schedule' || github.event_name == 'workflow_dispatch' "
        "|| inputs.allow_macos_x86_64_failure"
    )
    release = (ROOT / ".github/workflows/release.yml").read_text()
    assert expr in release and "default: false" in release
    assert "allow_macos_x86_64_failure" not in (ROOT / ".github/workflows/check.yml").read_text()

    # In workflow_call, github.event_name is inherited from the caller (push/release).
    def _allow(event: str, allow_input: bool = False) -> bool:
        return event in {"schedule", "workflow_dispatch"} or allow_input

    assert _allow("push", False) is False
    assert _allow("schedule", False) is True
    assert _allow("workflow_dispatch", False) is True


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
    assert "if: ${{ !cancelled() }}" in body
    needs = re.search(r"needs: \[(.+)\]|needs:\n((?:      - .+\n)+)", body)
    assert needs is not None
    listed = re.findall(r"\w[\w-]*", needs[1] or needs[2])
    assert set(listed) == set(jobs) - {aggregate}
    script = dedent(body.split("        run: |\n", 1)[1])
    ok = " ".join(["success"] * len(listed))

    def run(results: str) -> subprocess.CompletedProcess[str]:
        env = {**os.environ, "RESULTS": results}
        return subprocess.run(
            ["bash", "-eu", "-c", script], env=env, capture_output=True, text=True
        )

    assert run(ok).returncode == 0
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
    # The default of `_tests.yml` is the one list; CI, Full and Release use it.
    text = (ROOT / ".github/workflows/_tests.yml").read_text()
    areas = re.search(r"\n      areas: \{ type: string, default: '(.+)' \}\n", text)
    assert areas is not None
    assert json.loads(areas[1]) == list(AREAS)
    for workflow, job in (
        ("ci.yml", "tests"),
        ("full-verification.yml", "verify"),
        ("release.yml", "verify"),
    ):
        body = _jobs(workflow)[job]
        assert "uses: ./.github/workflows/_tests.yml" in body and "run_areas: true" in body, (
            workflow
        )
        assert "areas:" not in body.replace("run_areas:", ""), workflow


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


def test_studio_asset_generation_skips_typecheck_while_studio_check_runs_it() -> None:
    generate = subprocess.run(
        ["make", "-n", "-f", str(ROOT / "Makefile"), "studio-ui-generate"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    assert "tools/studio_ui.py" in generate.stdout
    assert "studio_typecheck" not in generate.stdout
    check = subprocess.run(
        ["make", "-n", "-f", str(ROOT / "Makefile"), "studio-ui-check"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    assert "studio_typecheck" in check.stdout
    assert "tools/studio_ui.py --check" in check.stdout


@pytest.mark.parametrize(
    ("installed_version", "binary_present", "expect_install"),
    [
        ("", False, True),
        ("0.7.7", True, False),
        ("0.7.6", True, True),
        ("", True, False),
    ],
)
def test_native_wheel_installs_cargo_auditable_only_when_missing_or_stale(
    tmp_path: Path, installed_version: str, binary_present: bool, expect_install: bool
) -> None:
    # Real `cargo` consumes `--version` itself and exits 0 even without cargo-auditable on PATH.
    log = tmp_path / "cargo.log"
    tools = tmp_path / "bin"
    tools.mkdir()
    cargo = tools / "cargo"
    cargo.write_text(
        "#!/bin/sh\n"
        'if [ "$1" = "install" ] && [ "$2" = "--list" ]; then\n'
        '  if [ -n "${TEST_AUDITABLE_LIST:-}" ]; then\n'
        '    printf "cargo-auditable v%s:\\n" "$TEST_AUDITABLE_LIST"\n'
        "  fi\n"
        "  exit 0\n"
        "fi\n"
        f'echo "$*" >> "{log}"\n'
        'if [ "$1" = "auditable" ] && [ "$2" = "--version" ]; then exit 0; fi\n'
    )
    cargo.chmod(0o755)
    if binary_present:
        auditable = tools / "cargo-auditable"
        auditable.write_text("#!/bin/sh\nexit 0\n")
        auditable.chmod(0o755)
    uv = tools / "uv"
    uv.write_text("#!/bin/sh\nmkdir -p dist/native\ntouch dist/native/stub.whl\n")
    uv.chmod(0o755)
    override = tmp_path / "override.mk"
    stub_targets = "studio-ui-assets cargo-about-install"
    override.write_text(f".PHONY: {stub_targets}\n{stub_targets}:\n\t@:\n")
    env = {
        **os.environ,
        "PATH": f"{tools}{os.pathsep}/usr/bin{os.pathsep}/bin",
        "TEST_AUDITABLE_LIST": installed_version,
    }
    result = subprocess.run(
        ["make", "-f", str(ROOT / "Makefile"), "-f", str(override), "native-wheel", f"UV={uv}"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    calls = log.read_text().splitlines() if log.exists() else []
    installed = any(line.startswith("install --locked cargo-auditable@") for line in calls)
    assert installed is expect_install, calls


def test_native_wheels_timeouts_and_caches_cover_every_platform() -> None:
    jobs = _jobs("_wheels.yml")
    macos = jobs["native-wheel-macos"]
    match = re.search(r"^    timeout-minutes: .* && (\d+) \|\| (\d+) }}$", macos, re.MULTILINE)
    assert match is not None and min(map(int, match.groups())) >= 45
    assert "Swatinem/rust-cache@" in macos
    assert 'cache-bin: "true"' in macos
    linux = jobs["native-wheel-linux"]
    assert "actions/cache/restore@" in linux and "actions/cache/save@" in linux
    assert "matrix.artifact" in linux and "steps.cache_key.outputs.image" in linux
    assert (
        "sudo chown -R" in linux
        and "if: matrix.artifact == 'manylinux-x86_64'\n        run: sudo chown" not in linux
    )
    areas = _jobs("_tests.yml")["areas"]
    assert "matrix.area == 'reports'" in areas and "make studio-ui-check" in areas
