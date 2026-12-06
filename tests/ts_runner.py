# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Run TypeScript tests with `node --test`: the repository holds no JavaScript test file.

esbuild bundles each `*.test.ts` file into a temporary folder. `node --test` runs the bundles.
"""

import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ESBUILD = ROOT / "studio/node_modules/.bin/esbuild"
TS_TESTS = Path(__file__).parent / "ts"


def toolchain_missing() -> str | None:
    """The reason the TypeScript tests cannot run here, or None."""
    return None if ESBUILD.exists() else "studio/node_modules is not installed"


def run_ts_tests(test_file: Path, work: Path) -> subprocess.CompletedProcess[str]:
    """Bundle one test file into `work` and run it. The caller reads the exit code and output."""
    bundle = work / (test_file.stem + ".mjs")
    subprocess.run(
        [
            str(ESBUILD),
            str(test_file),
            "--bundle",
            "--platform=node",
            "--format=esm",
            "--log-level=warning",
            f"--outfile={bundle}",
        ],
        check=True,
    )
    return subprocess.run(
        ["node", "--test", str(bundle)], capture_output=True, text=True, check=False
    )
