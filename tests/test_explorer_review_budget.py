# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression test: large relationship review payloads fit deterministically within 16 KiB."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from test_explorer_review_query import make_repo, node, req, scan_repo

from archkeel.explorer_queries import query
from archkeel.explorer_review_budget import (
    build_finding_index,
    fit_review_answer,
    match_indexed_findings,
)


def test_relationship_review_large_scope_fits_budget_and_preserves_unfiltered_counts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "large_edge"
    fn_count = 140
    provider_ops = [{"name": f"pub_{i}", "binding": f"app.provider.api:pub_{i}"} for i in range(40)]
    provider_ops.append(
        {"name": "planned_next", "binding": "app.provider.api:planned_next", "lifecycle": "planned"}
    )
    prov = node("provider", provides=[{"id": "api", "operations": provider_ops}])
    cons = req([f"api.pub_{i}" for i in range(40)] + ["api.planned_next"])

    prov_src = "\n".join(f"def pub_{i}() -> int:\n    return {i}\n" for i in range(fn_count))
    imports = ", ".join(f"pub_{i}" for i in range(fn_count))
    calls = "\n    ".join(f"pub_{i}()" for i in range(fn_count))
    cons_src = f"from app.provider.api import {imports}\n\ndef run() -> None:\n    {calls}\n"

    make_repo(root, cons_src, prov_src, prov, cons)
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = fp() or (None, None)

    reply = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 200},
        current=current,
        digests=digests,
    )
    encoded = json.dumps(reply).encode("utf-8")
    assert len(encoded) <= 16 * 1024, len(encoded)
    assert reply["truncated"] is True
    assert reply["condition_counts"]["covered"] == 80
    assert reply["condition_counts"]["uncovered"] == 200
    assert reply["condition_counts"]["planned_unobserved"] == 1
    assert reply["counts"]["underlying_sites"] == fn_count * 2
    assert reply["contract_grants"], "contract_grants should be preserved under budget pressure"
    assert reply["planned_declarations"], "planned_declarations should be preserved under pressure"
    if reply["observed_accesses"]:
        assert reply["next_cursor"] is not None


def test_fit_review_answer_queries_boundary_once_across_shrink_iterations() -> None:
    calls: list[int] = []
    accesses = [
        {"relation_id": f"r{i}", "condition": "covered", "payload": "x" * 200} for i in range(150)
    ]
    answer: dict[str, object] = {
        "observed_accesses": accesses,
        "findings": [],
        "coverage_gaps": [],
        "migration_candidates": [],
        "unresolved_sites": [],
        "known_targets": [],
        "planned_declarations": [],
        "contract_grants": [],
    }

    def boundary_for(drawn: int) -> dict[str, object]:
        calls.append(drawn)
        return {
            "component": "io",
            "inbound_grants": 1,
            "outbound_grants": 0,
            "internal_relationships": 10,
            "cross_component_relationships": 20,
            "outside_view_relationships": max(0, 500 - drawn),
        }

    fitted = fit_review_answer(
        answer,
        has_scan=True,
        grant_count=1,
        total=150,
        offset=0,
        scope="io",
        scope_desc="component io",
        unres_count=0,
        boundary_for=boundary_for,
    )
    assert calls == [0]
    shown = len(fitted["observed_accesses"])  # type: ignore[arg-type]
    assert shown < 150
    assert fitted["component_boundary"]["outside_view_relationships"] == 500 - shown  # type: ignore[index]


def test_match_indexed_findings_matches_evidence_location_pair_and_preserves_order() -> None:
    findings = [
        {
            "id": "f-ev",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-1"],
            "observed_binding": "app.io:secret",
        },
        {
            "id": "f-loc",
            "source_component": "other",
            "target_component": "io",
            "locations": [{"path": "runtime/run.py", "line": 42}],
            "observed_binding": "app.io:secret",
        },
        {
            "id": "f-pair-specific",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-unused"],
            "observed_binding": "app.io:uses:Helper.read",
        },
        {
            "id": "f-pair-noev",
            "source_component": "runtime",
            "target_component": "io",
            "source": "app.runtime.run",
        },
        {
            "id": "f-wrong-source",
            "source_component": "runtime",
            "target_component": "io",
            "source": "app.runtime.other",
        },
        {
            "id": "f-skip-ev-module-level",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-other"],
            "observed_binding": "app.io",
        },
        {
            "id": "f-skip-ev-other-binding",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-other"],
            "observed_binding": "app.io:other",
        },
    ]
    index = build_finding_index(findings)
    site_ev = {
        "evidence_ids": ["ev-1"],
        "locations": [{"path": "runtime/run.py", "line": 42}],
        "source_component": "runtime",
        "target_component": "io",
        "source_module": "app.runtime.run",
        "target_module": "app.io",
        "binding": "app.io:secret",
    }
    assert [f["id"] for f in match_indexed_findings(site_ev, index)] == [
        "f-ev",
        "f-loc",
        "f-pair-noev",
    ]
    site_member = {
        "evidence_ids": [],
        "locations": [],
        "source_component": "runtime",
        "target_component": "io",
        "source_module": "app.runtime.run",
        "target_module": "app.io",
        "binding": "app.io:Helper.read",
    }
    assert [f["id"] for f in match_indexed_findings(site_member, index)] == [
        "f-pair-specific",
        "f-pair-noev",
    ]
