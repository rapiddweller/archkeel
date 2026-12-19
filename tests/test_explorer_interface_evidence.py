# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Declared operations retain only evidenced definition and source identity."""

import json
import sqlite3
from pathlib import Path

import pytest
from test_explorer_identity_freshness import _mcp_tools
from test_explorer_planned_evidence import db as db
from test_explorer_planned_evidence import definition
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin, scan_repo
from test_explorer_review_query import studio_assets as studio_assets

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.definitions import definition_evidence
from archkeel.explorer.review.budget import fit_review_answer
from archkeel.explorer.review.sites import _interface_evidence
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint


def test_definition_and_source_are_independent(db):
    definition(db, module_file={"kind": "observed", "id": "FILE-1"})
    body = json.loads(
        db.execute("SELECT body FROM element WHERE id='definition:DEF-1'").fetchone()[0]
    )
    body["source"] = "ref-1"
    db.execute("UPDATE element SET body=? WHERE id='definition:DEF-1'", (json.dumps(body),))
    docs = {
        "provider": {
            "provides": [
                {
                    "id": "api",
                    "operations": [
                        {"name": "run", "binding": "pkg.mod:run"},
                        {"name": "missing", "binding": "pkg.mod:missing"},
                        {"name": "implicit"},
                    ],
                }
            ]
        }
    }
    components = {"component:provider": {"name": "provider"}}

    def evidence(operation=""):
        return _interface_evidence(
            db, docs, components, targets={"provider"}, has_scan=True, operation=operation, sites=[]
        )

    rows = evidence()
    assert rows[0]["definition_id"] == "definition:DEF-1"
    assert rows[0]["definition_evidence"] == "observed"
    assert rows[0]["source_evidence"] == "unknown" and rows[0]["source_reference"] is None
    assert rows[1]["definition_id"] is None and rows[1]["definition_evidence"] == "unknown"
    assert rows[2]["binding"] is None and rows[2]["definition_evidence"] == "unknown"
    db.execute(
        "INSERT INTO source_file(file_id,path,digest) VALUES (1,'pkg/mod.py',?)", ("a" * 64,)
    )
    db.execute("INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,'ref-1',1,1)")
    loc_id = 1
    db.execute("UPDATE element SET source_loc_id=? WHERE id='definition:DEF-1'", (loc_id,))
    assert evidence("api.run")[0]["source_reference"] == "ref-1"
    assert evidence("api.run")[0]["source_evidence"] == "reference_published"
    assert evidence("api.missing")[0]["definition_id"] is None
    assert definition_evidence(db, "pkg.mod:run", "component:wrong") == (None, None, None)
    db.execute("UPDATE element SET kind='binding' WHERE id='definition:DEF-1'")
    bound = evidence("api.run")[0]
    assert bound["definition_evidence"] == "unknown" and bound["definition_id"] is None
    assert bound["source_evidence"] == "binding_reference" and bound["source_reference"] == "ref-1"
    assert definition_evidence(db, "pkg.mod:run", "component:wrong") == (None, None, None)
    components["component:other"] = {"name": "provider"}
    docs["other"] = docs["provider"]
    assert {row["provider"] for row in evidence()} == {"provider"}
    assert not _interface_evidence(
        db, docs, components, targets={"absent"}, has_scan=True, operation="api.run", sites=[]
    )


def test_access_evidence_is_scoped_before_paging_and_preserves_ambiguity():
    with sqlite3.connect(":memory:") as db:
        docs = {
            "p": {
                "provides": [
                    {"id": "api", "operations": [{"name": "run", "binding": "m:run"}]},
                    {"id": "other", "operations": [{"name": "run", "binding": "m:run"}]},
                ]
            }
        }
        site = {"source_component": "c", "target_component": "p", "binding": "m:run"}
        allowed = site | {"condition": "covered", "granted_operation": "api.run"}
        violation = site | {"condition": "uncovered", "finding_ids": ["f"]}
        sites = [
            allowed,
            allowed | {"target_component": "q"},
            violation,
            site | {"condition": "undecided"},
            site | {"condition": "covered"},
        ]

        def selected():
            return _interface_evidence(
                db,
                docs,
                {"component:p": {}},
                targets={"p"},
                has_scan=False,
                operation="api.run",
                sites=sites,
            )[0]

        assert selected()["covered_sites"] == 1
        assert selected()["violation_sites"] == 0
        docs["p"]["provides"].pop()
        assert selected()["violation_sites"] == 1


def test_operation_sites_include_ungranted_imports_beyond_first_page(tmp_path, monkeypatch):
    core = resolve_core_bin()
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import allowed_op, forbidden_op\n",
        "def allowed_op(): return 1\ndef forbidden_op(): return 2\n",
        provider_ops(("allowed_op", None), ("forbidden_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fingerprint = scan_repo(root, tmp_path / "cache", core, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    review = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "limit": 1},
        current=current,
        digests=digests,
    )
    assert len(review["observed_accesses"]) == 1 and review["next_cursor"]
    assert [
        (row["operation"], row["covered_sites"], row["violation_sites"])
        for row in review["interface_implementations"]
    ] == [("allowed_op", 1, 0), ("forbidden_op", 0, 1)]


def test_real_review_preserves_verdict_and_selects_exact_operation(tmp_path: Path, monkeypatch):
    core = resolve_core_bin()
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import allowed_op\n",
        "def allowed_op(): return 1\n",
        provider_ops(("allowed_op", None), ("planned_op", "planned")),
        req(["api.allowed_op"]),
    )
    snap, fingerprint = scan_repo(root, tmp_path / "cache", core, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    verdict = query(snap, root, "verdict", {}, current=current, digests=digests)
    review = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider"},
        current=current,
        digests=digests,
    )
    rows = review["interface_implementations"]
    assert [row["operation"] for row in rows] == ["allowed_op", "planned_op"]
    assert rows[0]["definition_id"] and rows[0]["source_reference"]
    assert rows[1]["definition_evidence"] == "unknown" and rows[1]["definition_id"] is None
    selected = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "interface_operation": "api.planned_op"},
        current=current,
        digests=digests,
    )
    assert [row["operation"] for row in selected["interface_implementations"]] == ["planned_op"]
    tools = _mcp_tools(snap, root, fingerprint)
    mcp = tools["relationship_review"](provider="provider", interface_operation="api.planned_op")
    assert mcp["interface_implementations"] == selected["interface_implementations"]
    assert query(snap, root, "verdict", {}, current=current, digests=digests) == verdict
    for args in (
        {"interface_operation": "api.allowed_op"},
        {"provider": "provider", "interface_operation": "api."},
        {"provider": "provider", "interface_operation": ".allowed_op"},
        {"provider": "provider", "interface_operation": "bad@.allowed_op"},
    ):
        with pytest.raises(ValueError):
            query(snap, root, "relationship_review", args)
    missing = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "interface_operation": "api.not_published"},
        current=current,
        digests=digests,
    )
    assert missing["interface_operation_status"] == "not_published"
    assert missing["interface_implementations"] == []

    with sqlite3.connect(snap) as db:
        component = db.execute(
            "SELECT * FROM element WHERE kind='component' AND id='component:provider'"
        ).fetchone()
        assert component is not None
        db.execute("DELETE FROM element WHERE id=?", (component[0],))
    absent_topology = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "interface_operation": "api.allowed_op"},
        current=current,
        digests=digests,
    )
    assert absent_topology["interface_operation_status"] == "unavailable"
    assert absent_topology["interface_implementations"] is None
    with sqlite3.connect(snap) as db:
        db.execute("INSERT INTO element VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)", component)
        db.execute("DELETE FROM declared_document")
    monkeypatch.setattr("archkeel.explorer.review.identity._live_contract", lambda root: (None, {}))
    absent_document = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "interface_operation": "api.allowed_op"},
        current=current,
        digests=digests,
    )
    assert absent_document["interface_operation_status"] == "unavailable"
    assert absent_document["interface_implementations"] is None


def test_large_interface_reports_truncation_and_exact_drilldown(tmp_path: Path, monkeypatch):
    core = resolve_core_bin()
    root = tmp_path / "repo"
    ops = [(f"operation_{i:03d}", None) for i in range(120)]
    make_repo(
        root,
        "from app.provider.api import operation_000\n",
        "def operation_000(): pass\n",
        provider_ops(*ops),
        req(["api.operation_000"]),
    )
    snap, fingerprint = scan_repo(root, tmp_path / "cache", core, monkeypatch)
    current, digests = unpack_fingerprint(fingerprint)
    review = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["interface_implementations_total"] == 120
    assert review["truncated"] and len(review["interface_implementations"]) < 120
    assert review["drilldown"]["interface_implementations"]["total"] == 120
    selected = query(
        snap,
        root,
        "relationship_review",
        {"provider": "provider", "interface_operation": "api.operation_119"},
        current=current,
        digests=digests,
    )
    assert len(selected["interface_implementations"]) == 1
    assert selected["interface_implementations"][0]["operation"] == "operation_119"
    assert selected["interface_implementations"][0]["definition_evidence"] == "unknown"
    # A definition filter returns its own binding even when the provider page is truncated.
    first = review["interface_implementations"][0]
    assert first["operation"] == "operation_000" and first["definition_id"]
    for selected_id, expected in (
        (first["definition_id"], ["operation_000"]),
        ("definition:x", []),
    ):
        bound = query(
            snap,
            root,
            "relationship_review",
            {"provider": "provider", "definition": selected_id},
            current=current,
            digests=digests,
        )
        rows = bound["interface_implementations"]
        assert [row["operation"] for row in rows if row["definition_id"]] == expected
        # The other 119 operations have no observed definition and stay open, not absent.
        assert {row["definition_id"] for row in rows} <= {selected_id, None}
        assert bound["interface_implementations_total"] == 119 + len(expected)
        mcp = _mcp_tools(snap, root, fingerprint)["relationship_review"]
        same = mcp(provider="provider", definition=selected_id)
        assert same["interface_implementations"] == bound["interface_implementations"]
    with pytest.raises(ValueError, match="definition requires provider"):
        query(snap, root, "relationship_review", {"definition": first["definition_id"]})


def test_oversized_single_interface_evidence_is_explicitly_truncated():
    answer = {
        "observed_accesses": [],
        "findings": [],
        "coverage_gaps": [],
        "migration_candidates": [],
        "unresolved_sites": [],
        "known_targets": [],
        "planned_declarations": [],
        "contract_grants": [],
        "interface_implementations": [{"binding": "x" * 20000}],
    }
    fitted = fit_review_answer(
        answer,
        has_scan=True,
        grant_count=0,
        total=0,
        offset=0,
        scope="scope",
        scope_desc="provider:provider",
        unres_count=0,
        boundary_for=lambda _: None,
        scope_params={"provider": "provider"},
    )
    assert fitted["truncated"] is True
    assert fitted["interface_implementations"] == []
    assert fitted["interface_implementations_total"] == 1
    assert fitted["drilldown"]["interface_implementations"]["total"] == 1
