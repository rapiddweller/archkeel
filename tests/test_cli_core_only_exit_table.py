# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-432: the exit table of the default path, on one real project for each line of the table.

Consumer: a CI job that reads the exit code of `archkeel validate` or `archkeel report`. Code 0 is
only for a verdict that the core proved. A failure is 1. Each other result is 2: a source gap, a
rule kind that the core does not decide, and a profile that the core does not collect.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from rust_repository import CRATE_RULES, claims, component, outcome, repository, rule, statuses

ENUMS = rule(
    "ENUMS-IN-BASE",
    "symbol_placement",
    source="native",
    class_kinds=["enum"],
    allowed_sources=["native.base_crate"],
)
# A config without `language` selects the Python profile.
DART = '[scan]\nlanguage = "dart"\nroots = ["crates"]\nnamespace = "native"\n'


def _without_operations(part: dict[str, Any]) -> dict[str, Any]:
    return {key: value for key, value in part.items() if key != "public"}


# name: (changes of the fixture, exit code, status, a text that the result must name)
TABLE: dict[str, tuple[dict[str, Any], int, str | None, str]] = {
    "a proven pass": ({}, 0, "PASS", ""),
    "a proven failure": (
        {"components": (component("base", "base_crate"), component("app", "app"))},
        1,
        "FAIL",
        "REQUIRES: native.app -> native.base_crate",
    ),
    "a source gap": (
        {"files": {"crates/app/src/lib.rs": 'include!("generated.rs");\n'}},
        2,
        "UNKNOWN",
        "The macro include! adds code that the scan does not read",
    ),
    # The kind `symbol_placement` is removed in 5.0: a named refusal, no verdict.
    "a rule kind that the contract refuses": (
        {"rules": (*CRATE_RULES, ENUMS)},
        2,
        None,
        "(ENUMS-IN-BASE).kind symbol_placement: removed in 5.0",
    ),
    # AD-468: the core collects Dart; a tree without `pubspec.yaml` is a named gap, never PASS.
    # The contract holds no symbol-level operation: the core refuses that first for a Dart scan.
    "a Dart scan without a package": (
        {
            "config": DART,
            "components": (
                _without_operations(component("base", "base_crate")),
                component("app", "app", ("base",)),
            ),
        },
        2,
        "UNKNOWN",
        "no pubspec.yaml at the snapshot root",
    ),
}


@pytest.mark.parametrize("command", ["validate", "report"])
@pytest.mark.parametrize(("changes", "code", "status", "names"), TABLE.values(), ids=TABLE.keys())
def test_the_default_path_gives_the_exit_code_of_its_table(
    tmp_path: Path,
    core_binary: Path,
    command: str,
    changes: dict[str, Any],
    code: int,
    status: str | None,
    names: str,
) -> None:
    config = changes.get("config")
    fixture = {name: value for name, value in changes.items() if name != "config"}
    root = repository(tmp_path, core_binary, **fixture)
    if config is not None:
        (root / "archkeel.toml").write_text(config)
        commit_tree(root)

    found, document = outcome(root, command)

    assert (found, document["exit_code"], document["status"]) == (code, code, status), claims(
        document
    )
    assert not names or any(names in claim for claim in claims(document)), claims(document)
    if "rules" in changes:
        assert document["outcome"] == "command_refused"
        assert "frame" not in document
        return
    # Code 0 needs a PASS for each rule; no other line of the table may hold only PASS rows. A rule
    # without a decision has no row: the frame names it in `unsupported.rules` (AD-564).
    rows = set(statuses(document).values())
    if document["frame"].get("unsupported", {}).get("rules"):
        rows.add("UNKNOWN")
    assert (rows == {"PASS"}) == (code == 0), statuses(document)
