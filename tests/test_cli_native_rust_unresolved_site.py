# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 9: an unresolved written site is a measurement gap for the rules that read it.

The generic call below has no compiler-selected callee. It must never make a rule PASS, never
hide a decided FAIL, and never hold a rule that does not read written sites.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, statuses, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

# The compiler selects no callee for a default call on a projected associated type.
UNRESOLVED = (
    "pub trait Maker { type Item: Default; }\n"
    "pub fn build<M: Maker>() -> M::Item { M::Item::default() }\n"
)
USES_BASE = "use base_crate::make;\npub fn go() { make(); }\n"


def _run(tmp_path: Path, release_core: Path, requires: tuple[str, ...], monkeypatch) -> dict:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    root = repository(
        tmp_path / "repo",
        release_core,
        rules=CRATE_RULES,
        type_reach=True,
        components=(component("base", "base_crate"), component("app", "app", requires)),
        files={"crates/app/src/lib.rs": USES_BASE + UNRESOLVED},
    )
    return statuses(validate(root))


@needs_rustc_dev
def test_an_unresolved_site_holds_only_the_rule_that_reads_it(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    found = _run(tmp_path, release_core, ("base",), monkeypatch)
    assert found["REQUIRES"] == "UNKNOWN", found
    assert found["ASSIGNED"] == "PASS" and found["NO-CYCLES"] == "PASS", found


@needs_rustc_dev
def test_a_decided_fail_stays_a_fail_beside_an_unresolved_site(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    found = _run(tmp_path, release_core, (), monkeypatch)
    assert found["REQUIRES"] == "FAIL", found
    assert found["ASSIGNED"] == "PASS" and found["NO-CYCLES"] == "PASS", found
