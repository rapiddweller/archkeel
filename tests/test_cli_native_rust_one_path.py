# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3426: one production path for the compiler evidence of a Rust scan, through `archkeel
validate`.

The requested analysis selects compiler facts. Only the operator can allow a build
(`ARCHKEEL_ALLOW_BUILD`). `fixtures/P-rust-story` has a marker-6 root contract. The
premise `rust_type_reach` of the old mode is gone (AD-3426), so the verdict classes are: a proven
violation is FAIL at its site, and a clean tree is decided. Without the permission, a violation
that the code writes inside one crate is still FAIL at its site (#3118), and a clean tree is UNKNOWN
with its cause, never PASS. Each control has a mutation: the same check, run on a changed fixture,
must raise.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
import rust_repository as repo

ROOT = Path(__file__).resolve().parents[1]
RULE = "RESERVATION-NO-STOCK"
SITE = ("src/reservation.rs", 5)
USES = "use crate::stock::available as check_stock;"
CLEAN = "use crate::has_stock as check_stock;"
NOT_ALLOWED = "operator_not_allowed"

Result = tuple[int, dict[str, Any]]
Check = Callable[[Result], None]


def make(tmp: Path, core: Path, *, violation: bool) -> Path:
    root = tmp / "repo"
    shutil.copytree(ROOT / "fixtures/P-rust-story", root)
    if not violation:
        path = root / "src/reservation.rs"
        path.write_text(path.read_text().replace(USES, CLEAN))
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "fixture"],
    ):
        subprocess.run(["git", *command], cwd=root, check=True)
    repo._CORES[root.resolve()] = core
    return root


def run(tmp: Path, core: Path, *, violation: bool, allow: bool) -> Result:
    root = make(tmp, core, violation=violation)
    # The permission is set in the test: an environment cannot change the guarantee.
    return repo.outcome(root, "validate", allow_build=allow)


def _frame(result: Result) -> dict[str, Any]:
    return result[1].get("frame", {})


def _rule(result: Result) -> str | None:
    row = _frame(result).get("rules", {}).get(RULE)
    return row[1] if row else None


def _holds(result: Result) -> list[str]:
    return [hold["reason"] for hold in _frame(result).get("rule_holds", {}).get(RULE, [])]


def _sites(result: Result) -> list[tuple[str, int]]:
    frame = _frame(result)
    return [
        (frame["locations"][evidence]["path"], frame["locations"][evidence]["line"])
        for detail in frame.get("details", {}).get(RULE, [])
        for evidence in detail["evidence"]
    ]


def fails_at_its_site(result: Result) -> None:
    assert (result[0], result[1].get("status"), _rule(result)) == (1, "FAIL", "FAIL")
    assert _sites(result) == [SITE]


def passes_without_a_hold(result: Result) -> None:
    assert (result[0], result[1].get("status"), _rule(result)) == (0, "PASS", "PASS")
    assert _holds(result) == []


def passes_from_the_written_code(result: Result) -> None:
    # The direct rule passes. The other rules need the compiler, so the result stays UNKNOWN.
    assert (result[0], result[1].get("status"), _rule(result)) == (3, "UNKNOWN", "PASS")
    assert _holds(result) == []


def raises(check: Check, result: Result) -> None:
    with pytest.raises(AssertionError):
        check(result)


# 1. Property: the migrated contract keeps the proven violation as FAIL at its site.
def test_the_migrated_contract_fails_at_the_site_of_a_violation(
    release_core: Path, tmp_path: Path
) -> None:
    fails_at_its_site(run(tmp_path, release_core, violation=True, allow=True))


# Mutation 1: the violation is removed, so no FAIL and no site remain.
def test_mutation_1_a_clean_tree_has_no_violation_site(release_core: Path, tmp_path: Path) -> None:
    raises(
        fails_at_its_site,
        run(tmp_path, release_core, violation=False, allow=True),
    )


# 2. Property: the migrated contract decides a clean tree.
def test_the_migrated_contract_passes_a_clean_tree(release_core: Path, tmp_path: Path) -> None:
    passes_without_a_hold(run(tmp_path, release_core, violation=False, allow=True))


# Mutation 2: the violation is added, so the rule is no PASS.
def test_mutation_2_a_violation_is_no_pass(release_core: Path, tmp_path: Path) -> None:
    raises(
        passes_without_a_hold,
        run(tmp_path, release_core, violation=True, allow=True),
    )


# 3. Property: without the permission a written violation is FAIL at its site. The clean tree below
# is its mutation: no violation, so PASS.
def test_without_the_permission_a_written_violation_fails_at_its_site(
    release_core: Path, tmp_path: Path
) -> None:
    fails_at_its_site(run(tmp_path, release_core, violation=True, allow=False))


# 4. Property: without the permission the direct rule passes a clean tree.
def test_without_the_permission_a_clean_tree_passes_the_direct_rule(
    release_core: Path, tmp_path: Path
) -> None:
    passes_from_the_written_code(run(tmp_path, release_core, violation=False, allow=False))


# Mutation 4: the permission is given, so the cause is gone and the rule is decided.
def test_mutation_4_with_the_permission_the_rule_is_decided(
    release_core: Path, tmp_path: Path
) -> None:
    raises(
        passes_from_the_written_code,
        run(tmp_path, release_core, violation=False, allow=True),
    )


# 7. Property: a contract that still declares the removed premise `rust_type_reach` is refused by
# name (AD-3426). The refusal is no verdict: no PASS, no silent ignore.
REMOVED_PREMISE = "the premise rust_type_reach was removed in 5.0"


def declare_the_removed_premise(root: Path) -> None:
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["declarations"] = {
        "premises": [
            {
                "id": "RUST-FACTS",
                "name": "rust_type_reach",
                "rationale": "The fixture builds with its selected Rust toolchain.",
                "provenance": ["docs/architecture/inventory.md"],
            }
        ]
    }
    path.write_text(json.dumps(contract))
    done = ["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@e.x"]
    subprocess.run([*done, "commit", "-qam", "premise"], check=True)


def refused_by_name(tmp: Path, core: Path) -> Result:
    root = make(tmp, core, violation=False)
    declare_the_removed_premise(root)
    return repo.outcome(root, "validate", allow_build=True)


def refusal_names_the_premise(result: Result) -> None:
    code, document = result
    assert code == 2 and document["outcome"] == "command_refused", document
    assert "frame" not in document and document.get("status") is None, document
    assert REMOVED_PREMISE in json.dumps(document["refusal"]), document["refusal"]


def test_a_contract_with_the_removed_premise_is_refused_by_name(
    release_core: Path, tmp_path: Path
) -> None:
    refusal_names_the_premise(refused_by_name(tmp_path, release_core))


# Mutation 7: the same fixture without the premise is decided (no refusal), so the check must raise.
def test_mutation_7_a_contract_without_the_premise_is_no_refusal(
    release_core: Path, tmp_path: Path
) -> None:
    raises(
        refusal_names_the_premise,
        run(tmp_path, release_core, violation=False, allow=True),
    )
