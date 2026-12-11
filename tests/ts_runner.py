# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Run TypeScript tests with `node --test`: the repository holds no JavaScript test file.

esbuild bundles each `*.test.ts` file into a temporary folder. `node --test` runs the bundles.
"""

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ESBUILD = ROOT / "src/studio/node_modules/.bin/esbuild"
TYPESCRIPT = ROOT / "tools/browser-runtime/node_modules/typescript/lib/typescript.js"
TS_TESTS = Path(__file__).parent / "ts"


def toolchain_missing() -> str | None:
    """The reason the TypeScript tests cannot run here, or None."""
    if not ESBUILD.exists():
        return "src/studio/node_modules is not installed"
    return None if TYPESCRIPT.exists() else "tools/browser-runtime/node_modules is not installed"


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


def read_syntax(command: str, file: Path, work: Path, name: str = "") -> dict[str, object]:
    """Run `tests/ts/studio_syntax.ts` on one file with the TypeScript compiler API."""
    bundle = work / "studio_syntax.cjs"
    if not bundle.exists():
        subprocess.run(
            [
                str(ESBUILD),
                str(TS_TESTS / "studio_syntax.ts"),
                "--bundle",
                "--platform=node",
                "--format=cjs",
                "--log-level=warning",
                f"--alias:typescript={TYPESCRIPT}",
                f"--outfile={bundle}",
            ],
            check=True,
        )
    done = subprocess.run(
        ["node", str(bundle), command, str(file), name], capture_output=True, text=True, check=True
    )
    result: dict[str, object] = json.loads(done.stdout)
    return result
