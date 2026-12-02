# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rules 5 and 14: a Rust door rule needs compiler facts.

Facts that are not configured cannot check the rule: the contract load refuses it and names it.
Facts that were configured and failed leave the rule UNKNOWN with the typed cause. A rule that
reads no written site is not refused.
"""

from __future__ import annotations

import json
from pathlib import Path

from rust_repository import CRATE_RULES, outcome, repository

ASSIGNED, REQUIRES, _ = CRATE_RULES


def test_a_door_rule_without_configured_facts_is_refused_at_load_and_named(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(tmp_path / "off", release_core, rules=(ASSIGNED, REQUIRES), type_reach=False)
    code, document = outcome(root, "validate", allow_build=False)
    text = json.dumps(document)
    assert code == 2, text
    assert "Rust door rules need compiler facts" in text, text
    assert "REQUIRES (CompleteRequires)" in text, text
    assert "ASSIGNED" not in text.split("remove these rules:")[1][:80], text


def test_a_layout_only_rust_contract_without_facts_is_not_refused(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(tmp_path / "layout", release_core, rules=(ASSIGNED,), type_reach=False)
    code, document = outcome(root, "validate", allow_build=False)
    assert "Rust door rules need compiler facts" not in json.dumps(document)
    assert document["frame"]["rules"]["ASSIGNED"][1] == "PASS", document["frame"]["explained"]
    assert code in (0, 2)
