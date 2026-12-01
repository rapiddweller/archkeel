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
import subprocess
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, outcome, repository
from rustc_dev_support import use_worker_facts_cache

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


def test_facts_that_failed_leave_the_door_rule_unknown_with_the_typed_cause(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    root = repository(tmp_path / "failed", release_core, rules=(REQUIRES,), type_reach=True)
    # `cargo check --locked` cannot run without a lock file: the facts are configured and fail.
    (root / "crates/Cargo.lock").unlink()
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "drop the lock"], check=True)
    code, document = outcome(root, "validate", allow_build=True)
    frame = document["frame"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["explained"]
    causes = [
        gap["reason"]
        for gap in frame["collection_gaps"]
        if "compiler type-reach facts are unavailable" in gap["reason"]
    ]
    assert causes, frame["collection_gaps"]
    assert "the compiler facts failed (" in frame["explained"]["REQUIRES"], frame["explained"]
    assert code == 2


def test_a_layout_only_rust_contract_without_facts_is_not_refused(
    tmp_path: Path, release_core: Path
) -> None:
    root = repository(tmp_path / "layout", release_core, rules=(ASSIGNED,), type_reach=False)
    code, document = outcome(root, "validate", allow_build=False)
    assert "Rust door rules need compiler facts" not in json.dumps(document)
    assert document["frame"]["rules"]["ASSIGNED"][1] == "PASS", document["frame"]["explained"]
    assert code in (0, 2)
