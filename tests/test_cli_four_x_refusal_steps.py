# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The refusal of a 4.x contract names the guide, and the guide leads to a contract that is read.

Three 4.x shapes: `archkeel.toml` that names the contract (a), only `architecture-contract.json`
(b), and the 4.x flat JSON saved as `.archkeel.json` (c). The test does the steps that the text
names and the guide gives, then runs `validate`. The last run must read the contract: exit 0, 1
or 3, never a refusal. No text branches by language, so one Python project is enough.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

GUIDE = Path(__file__).resolve().parent.parent / "docs" / "migration-4-to-5.md"
ENV = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
    "NO_COLOR": "1",
}
FOUR_X = json.dumps({"schema_version": "2.2.0", "components": []})
SCAN = '[scan]\nroots = ["shop"]\nnamespace = "shop"\n'


def _run(root: Path, *argv: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-I", "-m", "archkeel.cli", *argv, "--root", str(root)],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
        timeout=600,
        env=ENV,
    )


def _guide_node() -> str:
    """The root node that section 7 of the guide gives for a hand-written contract."""
    section = GUIDE.read_text(encoding="utf-8").split("### Write the root node by hand")[1]
    return re.search(r"```json\n(.*?)\n```", section, re.S).group(1)  # type: ignore[union-attr]


@pytest.mark.parametrize("shape", ["a", "b", "c"])
def test_the_steps_of_a_4x_refusal_lead_to_a_contract_that_validate_reads(
    release_core: Path, tmp_path: Path, shape: str
) -> None:
    root = tmp_path
    (root / "shop").mkdir()
    (root / "shop" / "__init__.py").write_text("", encoding="utf-8")
    (root / "pyproject.toml").write_text(
        '[project]\nrequires-python = ">=3.11"\n', encoding="utf-8"
    )
    old = ".archkeel.json" if shape == "c" else "architecture-contract.json"
    (root / old).write_text(FOUR_X, encoding="utf-8")
    if shape == "a":
        toml = SCAN + 'contract = "architecture-contract.json"\n'
        (root / "archkeel.toml").write_text(toml, encoding="utf-8")
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "four-x"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=ENV, capture_output=True)

    refused = json.loads(_run(root, "validate", "--json").stdout)
    message = str(refused["refusal"]["message"])
    assert refused["outcome"] == "command_refused", refused
    assert "4.x" in message and "migration-4-to-5.md#7-" in message, message
    assert "archkeel init" not in message, message
    # A retired format is no missing file: the old fix sent the person back to the start.
    assert "check that the root node" not in _run(root, "validate", "--text").stdout

    # The steps of the text and of section 7 of the guide.
    if shape == "a":
        toml_file = root / "archkeel.toml"
        toml_file.write_text(SCAN, encoding="utf-8")
    if shape == "c":
        (root / ".archkeel.json").rename(root / "architecture-contract.json")
    (root / ".archkeel.json").write_text(_guide_node(), encoding="utf-8")
    done = _run(root, "validate", "--json")
    assert done.returncode in {0, 1, 3}, done.stdout
    assert json.loads(done.stdout)["outcome"] != "command_refused", done.stdout
