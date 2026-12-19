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
            }
        elif re.search(
            r"^  (push|pull_request|merge_group|workflow_dispatch|schedule):", head, re.MULTILINE
        ):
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
    assert len(AREAS) > 0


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
    override.write_text(".PHONY: studio-ui-assets\nstudio-ui-assets:\n\t@:\n")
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
