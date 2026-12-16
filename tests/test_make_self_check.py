# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-432, AD-478, AD-492, AD-1380: the self-check fails without a usable result of the core."""

import os
import subprocess
import sys
from pathlib import Path

import pytest
from self_check_support import fake_live_gate
from timeout_support import run_bounded

ROOT = Path(__file__).parents[1]

REFUSED = '{"status": "UNKNOWN", "exit_code": 2, "refusal": {"kind": "core_error", "message": "x"}}'


def test_the_self_check_requests_timings_only_when_given_a_path(tmp_path: Path) -> None:
    timings = tmp_path / "phase timings.json"
    for value in ("", str(timings)):
        result = subprocess.run(
            [
                "make",
                "-n",
                "-o",
                "core",
                "self-check",
                f"NATIVE_SELFCHECK_TIMINGS={value}",
            ],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=True,
        )
        assert ("--timings" in result.stdout) == bool(value)
        if value:
            assert f'--timings "{timings}"' in result.stdout


@pytest.mark.parametrize(
    "written",
    [REFUSED, "", None],
)
def test_a_self_check_without_a_usable_core_result_fails(
    tmp_path: Path, written: str | None
) -> None:
    """AD-432: a refusal or no result of the system run never passes the self-check gate."""
    uv = tmp_path / "uv"
    runner = tmp_path / "fake_gate.py"
    fake_live_gate(runner)
    write = "" if written is None else f"printf '%s' '{written}' | tee \"$out\"; "
    uv.write_text(
        '#!/bin/sh\ncase "$*" in\n'
        "  *tools/self_check_gate.py*) shift 4; "
        f'FAKE_UV="$0" exec "{sys.executable}" "{runner}" "$@";;\n'
        '  *archkeel\\ report*) for a in "$@"; do '
        '[ "$prev" = --output ] && out=$a; prev=$a; done; '
        f"{write}exit 2;;\n"
        '  *tools/self_check_summary.py*) echo "$*";;\n'
        f'  *) shift 3; exec "{sys.executable}" "$@";;\n'
        "esac\n"
    )
    uv.chmod(0o755)
    for name in ("tools/self_check_gate.py", "tools/self_scan_cache.py", "tools/system_parts.py"):
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_bytes((ROOT / name).read_bytes())
    (tmp_path / "src/engine").mkdir(parents=True)
    (tmp_path / "src/engine/archkeel.toml").write_text('[scan]\nlanguage = "rust"\n')
    (tmp_path / "src/engine/lib.rs").write_text("// one\n")
    env = {
        **os.environ,
        "MAKEFLAGS": "",
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@example.com",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@example.com",
    }
    for git in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "base"]):
        subprocess.run(["git", *git], cwd=tmp_path, env=env, check=True, capture_output=True)
    result = run_bounded(
        [
            "make",
            "-f",
            str(ROOT / "Makefile"),
            "-o",
            "core",
            "self-check",
            f"UV={uv}",
            "SYSTEM_RESULT=run/current.json",
        ],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert result.returncode == 2, result.stdout + result.stderr
    assert "tools/self_check_summary.py --status 1" in result.stdout
    assert "--result run/current.json" in result.stdout
    log = (tmp_path / "test-artifacts/selfcheck/self-validate.log").read_text()
    assert "verification command failed with exit 2" in log
    if written == REFUSED:
        assert "core_error: x" in log
    assert "as pinned in" not in log and "GREEN" not in log
