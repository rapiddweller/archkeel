# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Small Python, Dart and TypeScript repositories with a marker-6 contract tree.

Consumer: the tests that decide one rule or one window over a few files, with no component
structure of their own. The tree comes from `contract_tree`; this module adds the project files of a
language and the commit. A test that needs components passes `nodes`: a directory and its node.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
from typing import Any

from contract_tree import node, write_tree
from corpus_support import commit_tree

CONTRACT = ".archkeel.json"
PROVENANCE = ["README.md"]
PYTHON_DEFAULTS = {
    f"PYTHON-DEFAULT/app/{kind}": "PASS"
    for kind in ("getattr", "hasattr", "setattr", "delattr", "string_literal_compare")
}
SCANS = {
    "python": 'language = "python"\nroots = ["src"]\nnamespace = "app"\n',
    "dart": 'language = "dart"\nroots = ["lib"]\nnamespace = "shop"\n',
    "typescript": (
        'language = "typescript"\nroots = ["src"]\nnamespace = "app"\ntsconfig = "tsconfig.json"\n'
    ),
}
PROJECT_FILES = {
    "python": {"pyproject.toml": '[project]\nrequires-python = ">=3.11"\n'},
    "dart": {},
    "java": {},
    "typescript": {
        "tsconfig.json": '{"compilerOptions":{"allowJs":true},"include":["src"]}',
    },
}


def project(
    root: Path,
    language: str,
    files: dict[str, str | bytes],
    *,
    rules: list[dict[str, Any]] | None = None,
    declarations: dict[str, Any] | None = None,
    nodes: dict[str, dict[str, Any]] | None = None,
    scan: str | None = None,
) -> Path:
    """Write the files, the scan config and the tree below `root`, and commit them.

    `scan` replaces the default scan table of the language when a test needs other roots.
    """
    for name, text in {**PROJECT_FILES[language], "README.md": "# Fixture\n", **files}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode() if isinstance(text, str) else text)
    (root / "archkeel.toml").write_text(f"[scan]\n{scan or SCANS[language]}")
    fields: dict[str, Any] = {"rules": rules or []}
    if declarations:
        fields["declarations"] = declarations
    write_tree(root, node("app", **fields), nodes or {})
    commit_tree(root)
    return root


def rule(identifier: str, kind: str, **fields: Any) -> dict[str, Any]:
    return {
        "id": identifier,
        "kind": kind,
        "rationale": "The fixture states this rule.",
        "provenance": PROVENANCE,
        "decided_by": "architect",
        **fields,
    }


def window_pattern(index: int, kind: str, site: dict[str, Any]) -> dict[str, Any]:
    """One reviewed decision for an exact operation, with the digest that the core checks.

    The pattern names `architect` as its decider and `agent` as its author. The contract proves no
    human review, so the core rejects it with `human_authorization_missing`: it decides nothing.
    """
    pattern = {
        "id": "REVIEW-OPERATION" if index == 0 else f"REVIEW-OPERATION-{index}",
        "premise_id": "P-OPERATION" if index == 0 else f"P-OPERATION-{index}",
        "window_kind": kind,
        "site": {key: site[key] for key in ("path", "caller", "witness")},
        "decided_by": "architect",
        "authored_by": "agent",
        "approved_by": "Fixture reviewer",
        "rationale": "Accept the effect of this exact operation.",
    }
    encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return {**pattern, "entry_digest": hashlib.sha256(encoded.encode()).hexdigest()}


def approve(root: Path, kind: str, sites: list[dict[str, Any]]) -> None:
    """Write one window pattern for each site into the root node, and commit the tree."""
    path = root / CONTRACT
    document = json.loads(path.read_text())
    patterns = [window_pattern(index, kind, site) for index, site in enumerate(sites)]
    document.setdefault("declarations", {})["window_patterns"] = patterns
    path.write_text(json.dumps(document))
    commit_tree(root)


def replace_once(text: str, old: str, new: str) -> str:
    """Replace `old` in `text`, and fail when `old` is absent: a vacuous edit proves nothing."""
    assert old in text, f"{old!r} is not in the text"
    return text.replace(old, new)
