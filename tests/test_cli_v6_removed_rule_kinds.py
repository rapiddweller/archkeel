# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A removed rule kind is refused by name and gives no verdict (AD-2260 r.13, r.14).

The flat-contract form of this guarantee ran five kinds through four languages, and the matrix ran five more through one at contract load.
The marker-6 grammar removed those kinds, so the refusal is the `command_refused` envelope that
names the kind and the release. The core refuses before it collects, so the language only selects
the scan configuration. A control tree with a kind that exists gives a verdict, so the refusal
is not an effect of the tree.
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
REMOVED = [
    "source_ownership",
    "bounded_numeric_operand",
    "catalog_argument",
    "catalog_use",
    "forbidden_effect_under_condition",
    "call_owner",
    "symbol_placement",
    "boundary_types",
    "protocol_declarations",
    "forbidden_call_argument",
    "allowed_dependency",
]
CONFIG = {
    "python": 'language = "python"\nroots = ["src"]\nnamespace = "app"\n',
    "typescript": 'language = "typescript"\nroots = ["src"]\nnamespace = "app"\n',
    "dart": 'language = "dart"\nroots = ["lib"]\nnamespace = "app"\n',
    "rust": 'language = "rust"\nroots = ["crates"]\nnamespace = "app"\n',
}


def _rule(kind: str) -> dict[str, Any]:
    return {
        "id": "R",
        "kind": kind,
        "rationale": "Keep it.",
        "provenance": ["docs/a.md"],
        "decided_by": "architect",
        "source": "app",
    }


def _run(binary: Path, root: Path, language: str, rule: dict[str, Any] | None) -> dict[str, Any]:
    (root / "src/app").mkdir(parents=True)
    (root / "src/app/__init__.py").write_text("")
    (root / "docs").mkdir()
    (root / "docs/a.md").write_text("# a\n")
    (root / "archkeel.toml").write_text(f'[scan]\n{CONFIG[language]}contract = ".archkeel.json"\n')
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.11"\n')
    node = {"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Own it."]}
    if rule is not None:
        node["rules"] = [rule]  # type: ignore[assignment]
    (root / ".archkeel.json").write_text(json.dumps(node))
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(io.StringIO()):
            core_only.run(["validate", "--root", str(root), "--json"])
    return json.loads(output.getvalue())  # type: ignore[no-any-return]


@pytest.mark.parametrize("kind", REMOVED)
@pytest.mark.parametrize("language", sorted(CONFIG))
def test_a_removed_rule_kind_is_refused_by_name(
    release_core: Path, tmp_path: Path, language: str, kind: str
) -> None:
    envelope = _run(release_core, tmp_path, language, _rule(kind))
    assert envelope["outcome"] == "command_refused"
    assert envelope["status"] is None and "frame" not in envelope
    message = envelope["refusal"]["message"]
    assert kind in message and "removed in 5.0" in message, message


def test_the_same_tree_without_the_rule_gives_a_verdict(release_core: Path, tmp_path: Path) -> None:
    # Mutation of the refusal: remove the rule and the tree is no longer refused.
    envelope = _run(release_core, tmp_path, "python", None)
    assert envelope["outcome"] == "verdict", envelope
