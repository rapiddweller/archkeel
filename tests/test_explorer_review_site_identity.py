# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the identity of review sites and their findings."""

from __future__ import annotations

import sqlite3

import pytest

from archkeel.explorer.review.budget import (
    build_access_conformance_index,
    build_finding_index,
    match_access_conformance,
    match_indexed_findings,
    project_conformance_site,
)


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """The site identity checks do not use Studio assets."""
    return


def test_access_conformance_cannot_move_between_sites_with_the_same_binding() -> None:
    scope = {"source_component": "consumer", "target_component": "provider"}
    binding = "app.provider.api:run"
    covered = scope | {
        "fact_id": "IMP-1",
        "observed_binding": binding,
        "evidence": ["EVD-1"],
        "verdict": "covered",
    }
    index = build_access_conformance_index([covered])
    site = scope | {"fact_id": "IMP-1", "binding": binding, "evidence_ids": ["EVD-1"]}
    assert match_access_conformance(site, index) == covered
    assert (
        match_access_conformance(site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}, index)
        is None
    )
    assert match_access_conformance(site | {"fact_id": "IMP-2"}, index) is None
    assert match_access_conformance(site | {"target_component": "other"}, index) is None
    evidence_index = build_access_conformance_index([covered | {"fact_id": None}])
    assert match_access_conformance(site, evidence_index) == covered | {"fact_id": None}
    assert (
        match_access_conformance(site | {"binding": "app.provider.api:other"}, evidence_index)
        is None
    )


def test_finding_identity_requires_pair_and_site() -> None:
    finding = {
        "id": "f",
        "source_component": "a",
        "target_component": "b",
        "fact_ids": ["IMP-1"],
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
    }
    site = {
        "source_component": "a",
        "target_component": "b",
        "fact_id": "IMP-1",
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    index = build_finding_index([finding])
    assert match_indexed_findings(site, index) == [finding]
    assert not match_indexed_findings(site | {"fact_id": "IMP-2"}, index)
    assert not match_indexed_findings(site | {"source_component": "c"}, index)
    legacy = {key: value for key, value in finding.items() if key != "fact_ids"}
    index = build_finding_index([legacy])
    assert match_indexed_findings(site, index) == [legacy]
    assert not match_indexed_findings(site | {"evidence_ids": ["EVD-2"]}, index)
    assert not match_indexed_findings(site | {"target_component": "c"}, index)
    assert not match_indexed_findings(site | {"binding": "pkg:other"}, index)
    assert not match_indexed_findings(site | {"binding": "pkg:run.extra"}, index)


def test_classify_sites_keeps_colliding_binding_undecided() -> None:
    from archkeel.explorer.review.relationships import _classify_sites

    site = {
        "source_component": "a",
        "target_component": "b",
        "resolution": "resolved",
        "target_module": "pkg",
        "fact_id": "IMP-1",
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    finding = {
        "id": "f",
        "rule": "R",
        "source_component": "a",
        "target_component": "b",
        "fact_ids": ["IMP-1"],
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
    }
    other = site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}
    wrong_pair = site | {"source_component": "other"}
    rows, _, _, counts = _classify_sites(
        [site, other, wrong_pair],
        [],
        [finding],
        [],
        True,
        0,
        build_access_conformance_index([]),
    )
    assert [row["condition"] for row in rows] == ["uncovered", "undecided", "undecided"]
    assert counts["uncovered"] == 1 and counts["undecided"] == 2


def test_unresolved_site_needs_exact_eval_fact_for_a_decision() -> None:
    from archkeel.explorer.review.relationships import _classify_sites

    site: dict[str, object] = {
        "source_component": "a",
        "target_component": "b",
        "resolution": "unresolved",
        "target_module": "pkg",
        "fact_id": "SITE-1",
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    finding: dict[str, object] = {
        "id": "f",
        "rule": "R",
        "source_component": "a",
        "target_component": "b",
        "fact_ids": ["SITE-1"],
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
    }
    legacy = {key: value for key, value in finding.items() if key != "fact_ids"}
    for candidate, verified, expected in [
        (finding, True, "uncovered"),
        (legacy, True, "undecided"),
        (finding, False, "undecided"),
    ]:
        rows, _, _, _ = _classify_sites(
            [site], [], [candidate], [], verified, 0, build_access_conformance_index([])
        )
        assert rows[0]["condition"] == expected


@pytest.mark.parametrize(("fact_id", "expected"), [("SITE-1", "covered"), ("SITE-2", "undecided")])
def test_unresolved_site_conformance_needs_exact_fact(fact_id: str, expected: str) -> None:
    from archkeel.explorer.review.relationships import _classify_sites

    site: dict[str, object] = {
        "source_component": "a",
        "target_component": "b",
        "resolution": "unresolved",
        "target_module": "pkg",
        "fact_id": fact_id,
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    covered: dict[str, object] = {
        "source_component": "a",
        "target_component": "b",
        "fact_id": "SITE-1",
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
        "verdict": "covered",
    }
    rows, _, _, _ = _classify_sites(
        [site], [], [], [], True, 0, build_access_conformance_index([covered])
    )
    assert rows[0]["condition"] == expected


def test_classify_sites_keeps_eval_covered_site_separate_from_failing_site() -> None:
    from archkeel.explorer.review.relationships import _classify_sites

    site = {
        "source_component": "a",
        "target_component": "b",
        "resolution": "resolved",
        "target_module": "pkg",
        "fact_id": "IMP-1",
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    finding = {
        "id": "f",
        "rule": "R",
        "source_component": "a",
        "target_component": "b",
        "fact_ids": ["IMP-1"],
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
    }
    covered_site = site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}
    covered = {
        "source_component": "a",
        "target_component": "b",
        "fact_id": "IMP-2",
        "evidence": ["EVD-2"],
        "observed_binding": "pkg:run",
        "verdict": "covered",
    }
    rows, _, _, _ = _classify_sites(
        [site, covered_site],
        [],
        [finding],
        [],
        True,
        0,
        build_access_conformance_index([covered]),
    )
    assert [row["condition"] for row in rows] == ["uncovered", "covered"]


def test_empty_finding_fact_ids_do_not_claim_an_independently_covered_site() -> None:
    from archkeel.explorer.review.relationships import _classify_sites

    site = {
        "source_component": "a",
        "target_component": "b",
        "resolution": "resolved",
        "target_module": "pkg",
        "fact_id": "SITE-2",
        "evidence_ids": ["EVD-1"],
        "binding": "pkg:run",
    }
    synthetic_fail = {
        "id": "f",
        "rule": "R",
        "source_component": "a",
        "target_component": "b",
        "fact_ids": [],
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
    }
    covered = {
        "source_component": "a",
        "target_component": "b",
        "fact_id": "SITE-2",
        "evidence": ["EVD-1"],
        "observed_binding": "pkg:run",
        "verdict": "covered",
    }
    rows, _, _, _ = _classify_sites(
        [site],
        [],
        [synthetic_fail],
        [],
        True,
        0,
        build_access_conformance_index([covered]),
    )
    assert rows[0]["condition"] == "covered"
    assert not match_indexed_findings(site, build_finding_index([synthetic_fail]))
    legacy = {key: value for key, value in synthetic_fail.items() if key != "fact_ids"}
    assert match_indexed_findings(site, build_finding_index([legacy])) == [legacy]


def test_local_access_without_eval_evidence_does_not_claim_coverage() -> None:
    site = {
        "source_component": "authoring",
        "target_component": "authoring",
        "fact_id": "SITE-1",
        "evidence_ids": ["EVD-1"],
    }
    condition, row = project_conformance_site(site, None, {}, [])
    assert condition == row["condition"] == "undecided"
    assert row["fact_id"] == "SITE-1" and row["evidence_ids"] == ["EVD-1"]
    assert "Eval" in row["reason"] and "grant_id" not in row


def test_compiler_site_cannot_inherit_an_evidence_only_result() -> None:
    site = dict(
        kind="written_access",
        source_component="caller",
        target_component="owner",
        fact_id="SITE-1",
        evidence_ids=["E1"],
        binding="lib:Name",
    )
    evidence = dict(
        source_component="caller",
        target_component="owner",
        evidence=["E1"],
        observed_binding="lib:Name",
        verdict="covered",
    )
    assert match_access_conformance(site, build_access_conformance_index([evidence])) is None
    assert match_indexed_findings(site, build_finding_index([evidence])) == []
    exact = evidence | {"fact_id": "SITE-1"}
    held = exact | {"verdict": "undecided"}
    for rows in ([exact, held], [held, exact]):
        assert match_access_conformance(site, build_access_conformance_index(rows)) == held


def test_rust_imports_never_replace_missing_eval_accesses(native_schema: str) -> None:
    from archkeel.explorer.review.sites import ReviewSites, _written_accesses

    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)
    raw: dict[str, object] = {
        "source_component": "a",
        "target_component": "b",
        "kind": "import",
        "locations": [],
        "binding": "pkg:first",
        "relation_id": "I",
    }
    sites, imports = _written_accesses(db, ReviewSites([raw], {}, None, frozenset({"a"})), [], [])
    assert sites == []
    assert imports == [raw]


def test_conflicting_written_bindings_are_rejected_in_both_orders(native_schema: str) -> None:
    from archkeel.explorer.review.sites import ReviewSites, _written_accesses

    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)
    db.execute(
        "INSERT INTO rule_verdict(id,kind,status,body_json) "
        "VALUES ('R','complete_requires','FAIL','{}')"
    )
    row: dict[str, object] = {
        "rule": "R",
        "source_component": "a",
        "target_component": "b",
        "fact_id": "F",
        "observed_binding": "pkg:first",
    }
    other = row | {"observed_binding": "pkg:second"}
    for rows in ([row, other], [other, row]):
        with pytest.raises(ValueError, match="conflicting bindings"):
            _written_accesses(db, ReviewSites([], {}, None, frozenset({"a"})), rows, [])


def test_open_call_keeps_evidence_missing_from_eval_in_either_order(native_schema: str) -> None:
    from archkeel.explorer.review.sites import ReviewSites, _written_accesses

    db = sqlite3.connect(":memory:")
    db.executescript(native_schema)
    db.execute(
        "INSERT INTO rule_verdict(id,kind,status,body_json) "
        "VALUES ('R','complete_requires','PASS','{}')"
    )
    common = {"source_component": "a", "fact_id": "F", "part": "native"}
    access: dict[str, object] = {
        **common,
        "rule": "R",
        "target_component": "b",
        "observed_binding": "pkg:run",
        "evidence": ["E1"],
    }
    for ids in (["E1"], ["E1", "E2"], ["E2", "E1"]):
        call: dict[str, object] = {
            **common,
            "target_component": None,
            "kind": "call",
            "relation_id": "C",
            "locations": [],
            "binding": "run",
            "evidence_id": ids[0],
            "evidence_ids": ids,
        }
        sites, _ = _written_accesses(db, ReviewSites([call], {}, None), [access], [])
        assert [s["evidence_ids"] for s in sites if s["kind"] == "written_access"] == [["E1"]]
        assert [s for s in sites if s["kind"] == "call"] == ([call] if "E2" in ids else [])
