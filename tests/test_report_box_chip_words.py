# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A box describes deviations without deriving a verdict."""

import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

SCENE = Path(__file__).resolve().parents[1] / "native/report/assets/explorer/report-scene.js"
SCRIPT = """
const vm = require("node:vm");
const window = {};
vm.runInNewContext(require("node:fs").readFileSync(process.argv[1], "utf8"), { window });
const rows = JSON.parse(process.argv[2]);
console.log(window.ArchkeelReportScene.deviationChipText(rows));
"""
UNDECLARED = {"kind": "undeclared"}
UNUSED = {"kind": "allowed_unused"}


def chip(rows: list[dict[str, str]]) -> str:
    node = shutil.which("node")
    if node is None:
        if os.environ.get("CI"):
            pytest.fail("no node on this runner")
        pytest.skip("no node on this machine")
    done = subprocess.run(
        [node, "-e", SCRIPT, str(SCENE), json.dumps(rows)],
        capture_output=True,
        text=True,
        check=True,
        timeout=60,
    )
    return done.stdout.strip()


@pytest.mark.parametrize(
    ("rows", "text"),
    [
        ([UNDECLARED], "1 undeclared dependency inside"),
        ([UNDECLARED, UNDECLARED], "2 undeclared dependencies inside"),
        ([UNUSED], "1 unused permission inside"),
        ([UNDECLARED, UNUSED], "1 undeclared dependency · 1 unused permission inside"),
        ([], ""),
    ],
)
def test_the_words_describe_the_deviations(rows: list[dict[str, str]], text: str) -> None:
    assert chip(rows) == text
