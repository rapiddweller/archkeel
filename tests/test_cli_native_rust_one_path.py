# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3426: one production path for the compiler evidence of a Rust scan, through `archkeel
validate`.

The rules of the contract derive the need for compiler facts. The operator only allows the
compiler to run (`ARCHKEEL_ALLOW_BUILD`). `fixtures/P-rust-story` runs in two forms: flat, and
migrated to a marker-6 root contract. The premise `rust_type_reach` of the old mode is gone
(AD-3426), so both forms give the same verdict classes: a proven violation is FAIL at its site, a
clean tree is decided, and a run without the permission is UNKNOWN with its cause, never PASS. Each
control has a mutation: the same check, run on a changed fixture, must raise.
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


def make(tmp: Path, core: Path, *, migrated: bool, violation: bool) -> Path:
    root = tmp / "repo"
    shutil.copytree(ROOT / "fixtures/P-rust-story", root)
    for name in ("archkeel-uml.toml", "uml-contract.json"):
        (root / name).unlink()
    if not violation:
        path = root / "src/reservation.rs"
        path.write_text(path.read_text().replace(USES, CLEAN))
    if migrated:
        flat = json.loads((root / "architecture-contract.json").read_text())
        (root / "architecture-contract.json").unlink()
        node = {
            "schema": "archkeel-contract-6",
            "id": "inventory",
            "responsibilities": ["Check stock before reserving an item."],
            "rules": [flat["rules"][0]],
        }
        (root / ".archkeel.json").write_text(json.dumps(node))
        config = root / "archkeel.toml"
        config.write_text(
            config.read_text().replace('"architecture-contract.json"', '".archkeel.json"')
        )
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "fixture"],
    ):
        subprocess.run(["git", *command], cwd=root, check=True)
    repo._CORES[root.resolve()] = core
    return root


def run(tmp: Path, core: Path, *, migrated: bool, violation: bool, allow: bool) -> Result:
    root = make(tmp, core, migrated=migrated, violation=violation)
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


def unknown_without_the_permission(result: Result) -> None:
    assert (result[0], result[1].get("status"), _rule(result)) == (2, "UNKNOWN", "UNKNOWN")
    assert any(NOT_ALLOWED in why for why in _holds(result)), _holds(result)


def raises(check: Check, result: Result) -> None:
    with pytest.raises(AssertionError):
        check(result)


# 1. Property: the migrated contract keeps the proven violation as FAIL at its site.
def test_the_migrated_contract_fails_at_the_site_of_a_violation(
    release_core: Path, tmp_path: Path
) -> None:
    fails_at_its_site(run(tmp_path, release_core, migrated=True, violation=True, allow=True))


# Mutation 1: the violation is removed, so no FAIL and no site remain.
def test_mutation_1_a_clean_tree_has_no_violation_site(release_core: Path, tmp_path: Path) -> None:
    raises(
        fails_at_its_site,
        run(tmp_path, release_core, migrated=True, violation=False, allow=True),
    )


# 2. Property: the migrated contract decides a clean tree.
def test_the_migrated_contract_passes_a_clean_tree(release_core: Path, tmp_path: Path) -> None:
    passes_without_a_hold(run(tmp_path, release_core, migrated=True, violation=False, allow=True))


# Mutation 2: the violation is added, so the rule is no PASS.
def test_mutation_2_a_violation_is_no_pass(release_core: Path, tmp_path: Path) -> None:
    raises(
        passes_without_a_hold,
        run(tmp_path, release_core, migrated=True, violation=True, allow=True),
    )


# 3. Property: without the permission the rule is UNKNOWN with its cause, with or without a
# violation.
@pytest.mark.parametrize("violation", [True, False], ids=["violation", "clean"])
def test_without_the_permission_the_rule_is_unknown_with_its_cause(
    release_core: Path, tmp_path: Path, violation: bool
) -> None:
    unknown_without_the_permission(
        run(tmp_path, release_core, migrated=True, violation=violation, allow=False)
    )


# Mutation 3: the permission is given, so the cause is gone and the rule is decided.
@pytest.mark.parametrize("violation", [True, False], ids=["violation", "clean"])
def test_mutation_3_with_the_permission_the_rule_is_decided(
    release_core: Path, tmp_path: Path, violation: bool
) -> None:
    raises(
        unknown_without_the_permission,
        run(tmp_path, release_core, migrated=True, violation=violation, allow=True),
    )


# 4. Property (flat form, run before only with a violation): FAIL at the site. The premise of
# the old mode
# is gone (AD-3426), so no hold stands beside the proven FAIL.
def test_the_flat_contract_fails_at_the_site_of_a_violation(
    release_core: Path, tmp_path: Path
) -> None:
    result = run(tmp_path, release_core, migrated=False, violation=True, allow=True)
    fails_at_its_site(result)
    assert _holds(result) == []


# Mutation 4: the violation is removed, so no FAIL and no site remain.
def test_mutation_4_a_clean_flat_tree_has_no_violation_site(
    release_core: Path, tmp_path: Path
) -> None:
    raises(
        fails_at_its_site,
        run(tmp_path, release_core, migrated=False, violation=False, allow=True),
    )


# 5. Property (flat form, clean tree, not run before): PASS on complete compiler facts. Before,
# the declared
# premise held this row UNKNOWN; the only reason was that premise (see the table of the pull
# request).
def test_the_flat_contract_passes_a_clean_tree(release_core: Path, tmp_path: Path) -> None:
    passes_without_a_hold(run(tmp_path, release_core, migrated=False, violation=False, allow=True))


# Mutation 5: the violation is added, so the rule is no PASS.
def test_mutation_5_a_flat_violation_is_no_pass(release_core: Path, tmp_path: Path) -> None:
    raises(
        passes_without_a_hold,
        run(tmp_path, release_core, migrated=False, violation=True, allow=True),
    )


# 6. Property (flat form, missing capability, not run before): UNKNOWN with the cause of the
# permission.
def test_the_flat_contract_without_the_permission_is_unknown_with_its_cause(
    release_core: Path, tmp_path: Path
) -> None:
    unknown_without_the_permission(
        run(tmp_path, release_core, migrated=False, violation=True, allow=False)
    )


# Mutation 6: the permission is given, so the rule is no longer UNKNOWN on the cause.
def test_mutation_6_with_the_permission_the_flat_rule_is_decided(
    release_core: Path, tmp_path: Path
) -> None:
    raises(
        unknown_without_the_permission,
        run(tmp_path, release_core, migrated=False, violation=True, allow=True),
    )


# 7. Property: a flat contract that still declares the removed premise `rust_type_reach` is
# refused by
# name, also with a reviewed window decision beside it (a premise approval cannot be written in the
# flat grammar: `window_approvals` and the reach approvals are retired, `declarations.rs:40-42`,
# and a
# `window_patterns` record names its own `premise_id`, `window_patterns.rs:148`). The refusal is no
# verdict: no PASS, no stripped CONDITIONAL PASS, no silent ignore.
PATTERN = {
    "id": "P1",
    "premise_id": "CLAIM-1",
    "window_kind": "rust_dispatch",
    "bound": {"modules": ["inventory.inventory.reservation"]},
    "members": [
        {
            "module": "inventory.inventory.reservation",
            "path": "src/reservation.rs",
            "anchor": "1" * 64,
            "witness": "2" * 64,
        }
    ],
    "decided_by": "agent",
    "authored_by": "agent",
    "approved_by": "lead",
    "rationale": "The reviewed scope limits the effect.",
    "entry_digest": "0" * 64,
}
REMOVED_PREMISE = "the premise rust_type_reach was removed in 5.0 (AD-3426)"


def declare_the_removed_premise(root: Path, *, approved: bool) -> None:
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.25.0" if approved else "3.22.0"
    contract["declarations"] = {
        "premises": [
            {
                "id": "RUST-FACTS",
                "name": "rust_type_reach",
                "rationale": "The fixture builds with its selected Rust toolchain.",
                "provenance": ["docs/architecture/inventory.md"],
            }
        ],
        **({"window_patterns": [PATTERN]} if approved else {}),
    }
    path.write_text(json.dumps(contract))
    done = ["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@e.x"]
    subprocess.run([*done, "commit", "-qam", "premise"], check=True)


def refused_by_name(tmp: Path, core: Path, *, approved: bool) -> Result:
    root = make(tmp, core, migrated=False, violation=False)
    declare_the_removed_premise(root, approved=approved)
    return repo.outcome(root, "validate", allow_build=True)


def refusal_names_the_premise(result: Result) -> None:
    code, document = result
    assert code == 2 and document["outcome"] == "command_refused", document
    assert "frame" not in document and document.get("status") is None, document
    assert REMOVED_PREMISE in json.dumps(document["refusal"]), document["refusal"]


@pytest.mark.parametrize(
    "approved", [False, True], ids=["declared", "declared-with-a-reviewed-window"]
)
def test_a_flat_contract_with_the_removed_premise_is_refused_by_name(
    release_core: Path, tmp_path: Path, approved: bool
) -> None:
    refusal_names_the_premise(refused_by_name(tmp_path, release_core, approved=approved))


# Mutation 7: the same fixture without the premise is decided (no refusal), so the check must raise.
def test_mutation_7_a_contract_without_the_premise_is_no_refusal(
    release_core: Path, tmp_path: Path
) -> None:
    raises(
        refusal_names_the_premise,
        run(tmp_path, release_core, migrated=False, violation=False, allow=True),
    )
