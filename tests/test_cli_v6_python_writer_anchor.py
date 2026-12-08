# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An approval names ONE write: each `python_writer` window has its own anchor.

The anchor is the content identity of the statement under its item, without a position. Two
statements that read the same under the same item (`service.VALUE = 2; service.VALUE = 2`) had one
anchor, so an approval of one matched the other. The Nth identical statement now carries its
ordinal in the anchor; the first keeps the anchor of the content alone, so an approval of a lone
write stays valid. Each case runs the real core.
"""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path

import pytest
from test_cli_v6_python_own_state_writes import GIT

from archkeel.cli import core_only

SERVICE = "VALUE = 1\nOTHER = 1\n"


def writers(binary: Path, root: Path, client: str) -> list[tuple[int, str, str]]:
    """The line, the anchor and the statement of each `python_writer` window of `client.py`."""
    tree = {
        "src/app/__init__.py": "",
        "src/app/service.py": SERVICE,
        "src/app/client.py": client,
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
        'python = "3.12"\n',
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
        ".archkeel.json": json.dumps(
            {"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Own it."]}
        ),
    }
    for name, text in tree.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            core_only.run(["validate", "--root", str(root), "--json"])
    frame = json.loads(output.getvalue())["frame"]
    found = []
    for row in frame["windows"].get("WINDOWS-ACCEPTED", []):
        if row.get("window_kind") != "python_writer":
            continue
        witness = row["runtime_site"]["witness"]["python_writer"]
        found.append((row["line"], witness["anchor"], witness["statement"]))
    return sorted(found)


HEAD = "from app import service\n"


def test_two_identical_writes_have_two_anchors(release_core: Path, tmp_path: Path) -> None:
    found = writers(release_core, tmp_path, HEAD + "service.VALUE = 2; service.VALUE = 2\n")
    assert len(found) == 2, found
    assert len({anchor for _, anchor, _ in found}) == 2, found
    assert len({statement for _, _, statement in found}) == 1, found


def test_three_identical_writes_have_three_anchors(release_core: Path, tmp_path: Path) -> None:
    source = HEAD + "service.VALUE = 2\nservice.VALUE = 2\nservice.VALUE = 2\n"
    found = writers(release_core, tmp_path, source)
    assert len({anchor for _, anchor, _ in found}) == 3, found


def test_the_first_identical_write_keeps_the_anchor_of_a_lone_write(
    release_core: Path, tmp_path: Path
) -> None:
    lone = writers(release_core, tmp_path / "lone", HEAD + "service.VALUE = 2\n")
    twice = writers(
        release_core, tmp_path / "twice", HEAD + "service.VALUE = 2\nservice.VALUE = 2\n"
    )
    assert lone[0][1] == twice[0][1], (lone, twice)


def test_two_different_writes_keep_two_anchors(release_core: Path, tmp_path: Path) -> None:
    found = writers(release_core, tmp_path, HEAD + "service.VALUE = 2\nservice.OTHER = 2\n")
    assert len({anchor for _, anchor, _ in found}) == 2, found


def test_identical_writes_in_two_functions_are_two_items(
    release_core: Path, tmp_path: Path
) -> None:
    source = HEAD + "def a():\n    service.VALUE = 2\n\n\ndef b():\n    service.VALUE = 2\n"
    found = writers(release_core, tmp_path, source)
    assert len({anchor for _, anchor, _ in found}) == 2, found
