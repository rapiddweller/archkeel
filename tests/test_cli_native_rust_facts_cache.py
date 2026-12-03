# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Independent Rust scans share a cache without sharing a work lock."""

import json
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from rust_repository import repository, statuses
from rustc_dev_support import needs_rustc_dev

_SCAN = """
import json
import sys
from pathlib import Path
from rust_repository import _CORES, validate

root, core = map(Path, sys.argv[1:])
_CORES[root] = core
print(json.dumps(validate(root)))
"""

_BUILD = """
use std::{fs, path::Path, thread, time::{Duration, Instant}};

fn main() {
    let git = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.git");
    let ready = fs::OpenOptions::new()
        .write(true).create_new(true).open(git.join("compiler-ready"));
    if ready.is_ok() {
        let start = Instant::now();
        while !git.join("compiler-go").is_file() {
            assert!(start.elapsed() < Duration::from_secs(30));
            thread::sleep(Duration::from_millis(20));
        }
    }
}
"""


def _scan(root: Path, core: Path, env: dict[str, str]) -> dict[str, str]:
    run = subprocess.run(
        [sys.executable, "-c", _SCAN, str(root), str(core)],
        env={**env, "PYTHONPATH": str(Path(__file__).parent)},
        capture_output=True,
        check=True,
        text=True,
        timeout=120,
    )
    return statuses(json.loads(run.stdout))


def _await_file(path: Path) -> None:
    deadline = time.monotonic() + 15
    while not path.is_file():
        assert time.monotonic() < deadline, f"The scan did not reach {path}"
        time.sleep(0.02)


@needs_rustc_dev
def test_distinct_workspaces_overlap_and_the_same_workspace_waits(
    tmp_path: Path, release_core: Path
) -> None:
    env = {**os.environ, "ARCHKEEL_FACTS_CACHE": str(tmp_path / "facts")}
    subprocess.run([release_core, "prepare-rustc-facts"], env=env, check=True, timeout=120)
    roots = [
        repository(
            tmp_path / name, release_core, files={"crates/app/build.rs": _BUILD}, type_reach=True
        ).resolve()
        for name in ("first", "other")
    ]
    first, other = (root / ".git" for root in roots)
    with ThreadPoolExecutor(max_workers=3) as pool:
        initial = pool.submit(_scan, roots[0], release_core, env)
        try:
            _await_file(first / "compiler-ready")
            same = pool.submit(_scan, roots[0], release_core, env)
            different = pool.submit(_scan, roots[1], release_core, env)
            _await_file(other / "compiler-ready")
            (other / "compiler-go").touch()
            assert different.result(timeout=30)["REQUIRES"] == "PASS"
            assert not same.done()
        finally:
            (first / "compiler-go").touch()
            (other / "compiler-go").touch()
        assert initial.result()["REQUIRES"] == "PASS"
        assert same.result()["REQUIRES"] == "PASS"
    assert not list((tmp_path / "facts" / "descriptors").iterdir())
