# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The self-check uses exact-input cache hits and rejects failed scans."""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from self_check_support import fake_live_gate
from timeout_support import run_bounded

ROOT = Path(__file__).parents[1]
GOOD: dict[str, Any] = {
    "protocol": "archkeel-core-frame-2",
    "mode": "verification",
    "outcome": "completed",
    "contract_digest": "0" * 64,
    "status": "PASS",
    "rules": {"R": ["forbidden_dependency", "PASS"]},
    "details": {},
    "violations": {},
    "coverage": [{"part": "core"}],
    "topology": {"total": {"modules": 1}, "modules": [{"path": "native/lib.rs"}]},
    "system": {
        "document": "docs/architecture/architecture-system.json",
        "parts": [{"id": "core", "config": "native/archkeel.toml", "rules": ["R"]}],
    },
    "self_test": {"collect": {"contract_files": {"native/archkeel.toml": "0" * 64}}},
}


def environment() -> dict[str, str]:
    return {
        **os.environ,
        "MAKEFLAGS": "",
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@example.com",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@example.com",
    }


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    uv = tmp_path / "uv"
    runner = tmp_path / "fake_gate.py"
    fake_live_gate(runner)
    root = tmp_path / "repo"
    scan = json.dumps(
        GOOD
        | {
            "coverage": [
                {
                    "linked": True,
                    "snapshot": {"root": str(root)},
                    "inputs": [
                        {
                            "path": "native/lib.rs",
                            "digest": "SCAN_DIGEST_VALUE",
                        }
                    ],
                }
            ]
        }
    ).replace("SCAN_DIGEST_VALUE", "'\"$CURRENT_DIGEST\"'")
    uv.write_text(
        '#!/bin/sh\ncase "$*" in\n'
        "  *tools/self_check_gate.py*) shift 4; "
        f'FAKE_UV="$0" exec "{sys.executable}" "{runner}" "$@";;\n'
        '  *archkeel\\ report*) echo scan >> "$SCAN_LOG"; for a in "$@"; do '
        '[ "$prev" = --output ] && out=$a; prev=$a; done; '
        '[ -z "$MUTATE_INPUT" ] || printf changed > native/lib.rs; '
        f"printf '%s' '{scan}' > \"$out\"; "
        '[ -z "$MISMATCH_FRAME" ] || printf "{}" > "$out"; '
        'printf \'%s\' \'{"outcome":"\'"${RUN_OUTCOME:-verdict}"\'",'
        f'"exit_code":0,"status":"PASS","frame":{scan}}}\'; '
        'exit "${SCAN_EXIT:-0}";;\n'
        "  *tools/self_check_summary.py*) exit 0;;\n"
        f'  *) shift 3; exec "{sys.executable}" "$@";;\n'
        "esac\n"
    )
    uv.chmod(0o755)
    for name in ("tools/self_check_gate.py", "tools/self_scan_cache.py", "tools/system_parts.py"):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_bytes((ROOT / name).read_bytes())
    for name, text in {
        ".gitignore": "__pycache__/\ntest-artifacts/\n",
        "native/lib.rs": "// one\n",
        "native/archkeel.toml": "[scan]\n",
        ".archkeel.json": '{"id": "archkeel"}',
        "native/.archkeel.json": '{"id": "core"}',
        "docs/architecture/architecture-system.json": json.dumps(
            {"parts": [{"id": "core", "config": "native/archkeel.toml"}]}
        ),
    }.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "base"]):
        subprocess.run(["git", *step], cwd=root, env=environment(), check=True, capture_output=True)
    return root


def make(
    repo: Path, cache: Path | None, scan_exit: int = 0, **extra: str
) -> subprocess.CompletedProcess[str]:
    log = repo.parent / "scans.log"
    log.touch()
    env = {
        **environment(),
        "SCAN_LOG": str(log),
        "SCAN_EXIT": str(scan_exit),
        "CURRENT_DIGEST": hashlib.sha256((repo / "native/lib.rs").read_bytes()).hexdigest(),
        **extra,
    }
    if cache is not None:
        env["ARCHKEEL_SELFSCAN_CACHE"] = str(cache)
    return run_bounded(
        ["make", "-f", str(ROOT / "Makefile"), "-o", "core", "self-check"]
        + [f"UV={repo.parent / 'uv'}"],
        cwd=repo,
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )


def scans(repo: Path) -> int:
    return len((repo.parent / "scans.log").read_text().split())


def gate_log(repo: Path) -> str:
    return (repo / "test-artifacts/selfcheck/self-validate.log").read_text()


def saved(repo: Path, result: dict[str, Any]) -> Path:
    document = repo.parent / "saved.json"
    document.write_text(json.dumps(result))
    cache = repo.parent / "cache"
    tool = [sys.executable, "tools/self_scan_cache.py", "save", "--result", str(document)]
    done = subprocess.run([*tool, "--dir", str(cache)], cwd=repo, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return cache


def test_without_a_cache_the_scan_runs(repo: Path) -> None:
    done = make(repo, None)
    assert done.returncode == 0 and "GREEN" in gate_log(repo)
    assert scans(repo) == 1


def test_an_unbound_cache_entry_triggers_a_scan(repo: Path) -> None:
    done = make(repo, saved(repo, GOOD))
    assert done.returncode == 0, done.stdout + done.stderr
    log = gate_log(repo)
    assert "self-scan: reused the result of" not in log and "GREEN" in log
    assert scans(repo) == 1


def test_an_unbound_cached_failure_also_triggers_a_scan(repo: Path) -> None:
    failing = json.loads(json.dumps(GOOD))
    failing["status"] = "FAIL"
    failing["rules"]["R"][1] = "FAIL"
    done = make(repo, saved(repo, failing))
    assert done.returncode == 0 and "GREEN" in gate_log(repo)
    assert scans(repo) == 1


def test_a_failed_delivery_cannot_pass_with_a_valid_saved_frame(repo: Path) -> None:
    done = make(repo, None, scan_exit=2)
    assert done.returncode != 0
    assert scans(repo) == 1


def test_a_passing_frame_alone_does_not_prove_a_current_run(repo: Path) -> None:
    path = repo.parent / "historical.json"
    path.write_text(json.dumps(GOOD))
    done = subprocess.run(
        [
            sys.executable,
            "tools/self_check_gate.py",
            str(path),
            "docs/architecture/architecture-system.json",
        ],
        cwd=repo,
        capture_output=True,
        text=True,
    )
    assert done.returncode != 0
    assert "GREEN" not in done.stdout


@pytest.mark.parametrize(
    ("flag", "message"),
    [
        ("MUTATE_INPUT", "inputs changed during the run"),
        ("MISMATCH_FRAME", "delivered frame differs"),
    ],
)
def test_a_live_run_requires_matching_evidence(repo: Path, flag: str, message: str) -> None:
    done = make(repo, None, **{flag: "1"})
    assert done.returncode != 0
    assert message in gate_log(repo)
    assert "GREEN" not in gate_log(repo)


def test_a_live_run_rejects_an_input_digest_from_another_scan(repo: Path) -> None:
    done = make(repo, None, CURRENT_DIGEST="0" * 64)
    assert done.returncode != 0
    assert "inputs do not match the published evidence" in gate_log(repo)
    assert "GREEN" not in gate_log(repo)


def test_a_live_run_rejects_failed_delivery_even_with_zero_exit(repo: Path) -> None:
    done = make(repo, None, RUN_OUTCOME="delivery_failed")
    assert done.returncode != 0
    assert "did not complete verification and delivery" in gate_log(repo)


@pytest.mark.parametrize(
    ("mode", "outcome"),
    [("discovery", "completed"), ("verification", "refused"), ("verification", "failed")],
)
def test_a_nonverification_outcome_cannot_pass(repo: Path, mode: str, outcome: str) -> None:
    result = dict(GOOD, mode=mode, outcome=outcome)
    path = repo.parent / "result.json"
    path.write_text(json.dumps(result))
    done = subprocess.run(
        [
            sys.executable,
            "tools/self_check_gate.py",
            str(path),
            "docs/architecture/architecture-system.json",
        ],
        cwd=repo,
        capture_output=True,
        text=True,
    )
    assert done.returncode != 0


def test_a_changed_input_or_a_damaged_entry_runs_the_scan(repo: Path) -> None:
    cache = saved(repo, GOOD)
    (repo / "native/lib.rs").write_text("// two\n")
    assert make(repo, cache).returncode == 0
    assert scans(repo) == 1
    (repo / "native/lib.rs").write_text("// one\n")
    (cache / "entry.json").write_text("{damaged")
    done = make(repo, cache)
    assert done.returncode == 0 and scans(repo) == 2, done.stdout + done.stderr
