# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A retired contract format is refused by name and gives no verdict (WP-A).

Each form that an earlier release read has one case: a flat contract file, a node of the marker-5
generation, a `contract =` key of the configuration and a JSON system document. The core refuses
before it collects. The refusal says RETIRED FORMAT and what to do. A control tree with a marker-6
node gives a verdict, so the refusal is not an effect of the tree.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest

from archkeel.cli import core_only

GIT = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
}
CONFIG = '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
NODE = {"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Own it."]}
FLAT = {"schema_version": "3.26.0", "components": [], "rules": []}
MARKER_5 = {**NODE, "schema": "archkeel-contract-5", "forbidden_responsibilities": []}


def _run(
    binary: Path, root: Path, *, node: dict[str, Any], config: str, name: str = "archkeel.toml"
) -> dict[str, Any]:
    (root / "src/app").mkdir(parents=True)
    (root / "src/app/__init__.py").write_text("")
    (root / name).write_text(config)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.11"\n')
    (root / ".archkeel.json").write_text(json.dumps(node))
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    arguments = ["validate", "--root", str(root), "--config", name, "--json"]
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(io.StringIO()):
            core_only.run(arguments)
    return json.loads(output.getvalue())  # type: ignore[no-any-return]


@pytest.mark.parametrize(
    ("case", "node", "config", "name", "words"),
    [
        ("flat contract file", FLAT, CONFIG, "archkeel.toml", "flat contract"),
        ("marker-5 node", MARKER_5, CONFIG, "archkeel.toml", '"archkeel-contract-5"'),
        ("contract key", NODE, CONFIG + 'contract = "c.json"\n', "archkeel.toml", "scan.contract"),
        ("system document", NODE, json.dumps({"system": {"parts": []}}), "system.json", "system"),
    ],
)
def test_a_retired_format_is_refused_as_retired_with_the_action(
    release_core: Path,
    tmp_path: Path,
    case: str,
    node: dict[str, Any],
    config: str,
    name: str,
    words: str,
) -> None:
    envelope = _run(release_core, tmp_path, node=node, config=config, name=name)
    assert envelope["outcome"] == "command_refused", (case, envelope)
    assert envelope["status"] is None and "frame" not in envelope
    message = envelope["refusal"]["message"]
    assert "RETIRED FORMAT" in message and words in message, (case, message)
    assert "migration-4-to-5.md#7-" in message, (case, message)
    assert "archkeel init" not in message, (case, message)
    if case == "contract key":
        assert "delete the key" in message.lower(), (case, message)


def test_the_same_tree_as_marker_6_gives_a_verdict(release_core: Path, tmp_path: Path) -> None:
    envelope = _run(release_core, tmp_path, node=NODE, config=CONFIG)
    assert envelope["outcome"] == "verdict", envelope
