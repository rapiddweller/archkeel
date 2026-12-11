# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the design Inspector derivations on real Target replies, without a browser."""

import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
ESBUILD = ROOT / "src/studio/node_modules/.bin/esbuild"


def test_design_inspector_derivations() -> None:
    """Bundle the TypeScript checks into a temporary folder, then run them with `node --test`."""
    assert ESBUILD.is_file(), "Install the Studio packages: the checks need the pinned esbuild."
    with TemporaryDirectory() as folder:
        bundle = Path(folder) / "design_inspector_checks.mjs"
        subprocess.run(
            [
                str(ESBUILD),
                "tests/design_inspector_checks.ts",
                "--bundle",
                "--platform=node",
                "--format=esm",
                f"--outfile={bundle}",
                "--log-level=warning",
            ],
            cwd=ROOT,
            check=True,
        )
        subprocess.run(["node", "--test", str(bundle)], cwd=ROOT, check=True)
