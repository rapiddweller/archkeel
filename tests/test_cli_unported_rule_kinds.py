# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Validate and report refuse retired rule kinds before they produce a frame."""

from __future__ import annotations

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, outcome, repository, rule

OWNERSHIP = rule(
    "PLACED",
    "source_ownership",
    source="native",
    mode="confined",
    symbols=["native.app.helper"],
    owner="native.app",
    roles=["definition", "read"],
)
TYPES = rule("TYPED", "boundary_types", source="native.app")


@pytest.mark.parametrize("command", ["validate", "report"])
@pytest.mark.parametrize(
    ("retired", "hint"), [(OWNERSHIP, "declare module ownership"), (TYPES, "type checker")]
)
def test_retired_rules_refuse_the_contract_with_a_migration_hint(
    tmp_path: Path, core_binary: Path, command: str, retired: dict, hint: str
) -> None:
    root = repository(tmp_path, core_binary, rules=(*CRATE_RULES, retired), type_reach=True)

    code, document = outcome(root, command)

    assert code == document["exit_code"] == 2, document
    assert document["outcome"] == "command_refused"
    assert "frame" not in document
    message = document["refusal"]["message"]
    assert retired["id"] in message
    assert retired["kind"] in message
    assert hint in message
