# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review selection must distinguish unknown components, missing evidence and empty scopes."""

import json
import sqlite3
from pathlib import Path

import pytest
from test_explorer_review_query import (
    make_repo,
    provider_ops,
    req,
    resolve_core_bin,
    scan_repo,
)
from test_explorer_review_query import studio_assets as studio_assets

from archkeel.explorer.query.dispatch import query


@pytest.fixture
def snapshot(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    make_repo(
        tmp_path,
        "from app.provider.api import allowed, private\n",
        "def allowed(): pass\ndef private(): pass\n",
        provider_ops(("allowed", None)),
        req(["api.allowed"]),
    )
    snap, _ = scan_repo(
        tmp_path, tmp_path.parent / f"{tmp_path.name}-cache", resolve_core_bin(), monkeypatch
    )
    return snap


def test_review_checks_each_selector_before_reporting_empty(snapshot: Path, tmp_path: Path) -> None:
    for role, selection in (
        ("component", {"component": "ghost"}),
        ("consumer", {"consumer": "ghost"}),
        ("provider", {"provider": "ghost"}),
        ("consumer", {"consumer": "ghost", "provider": "provider"}),
        ("provider", {"consumer": "consumer", "provider": "component:ghost"}),
    ):
        with pytest.raises(ValueError, match=f"unknown {role}"):
            query(snapshot, tmp_path, "relationship_review", selection)
    # Both endpoints exist. The reverse direction has no facts.
    empty = query(
        snapshot, tmp_path, "relationship_review", {"consumer": "provider", "provider": "consumer"}
    )
    assert empty["counts"]["underlying_sites"] == 0
    assert empty["observed_accesses"] == [] and empty["contract_grants"] == []
    with sqlite3.connect(snapshot) as db:
        complete, truncated = db.execute(
            "SELECT complete,truncated FROM verification_summary"
        ).fetchone()
        assert empty["coverage"]["complete"] is (None if complete is None else bool(complete))
        assert empty["coverage"]["truncated"] is (None if truncated is None else bool(truncated))
        db.execute("UPDATE verification_summary SET complete=0,truncated=1")
    partial = query(
        snapshot, tmp_path, "relationship_review", {"consumer": "provider", "provider": "consumer"}
    )
    assert partial["coverage"]["complete"] is False
    assert partial["coverage"]["truncated"] is True
    assert partial["truncated"] is False


def test_provider_without_accesses_keeps_its_own_gaps(snapshot: Path, tmp_path: Path) -> None:
    with sqlite3.connect(snapshot) as db:
        db.execute("DELETE FROM gap")
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,'{}')",
            [
                ("component:api", "api", "component", "system"),
                ("component:api_client", "api_client", "component", "system"),
                ("module:client", "other.api_client", "module", "component:api_client"),
            ],
        )
        db.executemany(
            "INSERT INTO gap(id,kind,subject,reason,body_json) VALUES (?,'example',?,'gap',?)",
            [
                (key, subject, json.dumps({"subjects": [subject]}))
                for key, subject in [
                    ("client", "other.api_client"),
                    ("consumer", "component:consumer"),
                    ("module", "app.consumer.use"),
                    ("unknown", "unassigned"),
                ]
            ],
        )
    for args, expected in [
        ({"provider": "api"}, set()),
        ({"component": "api"}, set()),
        ({"provider": "api_client"}, {"client"}),
        ({"provider": "consumer"}, {"consumer", "module"}),
        ({}, {"client", "consumer", "module", "unknown"}),
    ]:
        full = query(snapshot, tmp_path, "relationship_review", args)
        compact = query(snapshot, tmp_path, "relationship_review", args | {"compact": True})
        if args:
            assert full["counts"]["underlying_sites"] == compact["counts"]["underlying_sites"] == 0
        assert {gap["gap_row_id"] for gap in full["coverage_gaps"]} == expected
        assert full["coverage_gap_count"] == compact["coverage_gap_count"] == len(expected)
        assert full["unattributed_gap_count"] == compact["unattributed_gap_count"] == 1


@pytest.mark.parametrize(
    "parts,path,published,expected",
    [
        (("native",), "src/input.rs", None, "native"),
        (("native", "other"), "src/input.rs", None, None),
        (("native", "other"), "src/input.rs", "other", "other"),
        (("native",), "src/app/provider/api.py", None, None),
    ],
)
def test_written_access_uses_only_an_unambiguous_source_part(
    snapshot: Path,
    tmp_path: Path,
    parts: tuple[str, ...],
    path: str,
    published: str | None,
    expected: str | None,
) -> None:
    evidence = {"evidence": ["EVD-1"], "locations": [{"path": path, "line": 2}]}
    if published is not None:
        evidence["part"] = published
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) VALUES "
            "('component:reader','reader','component','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,part,language,body) "
            "VALUES (?,'reader.input','module','component:reader','src/input.rs',?,'rust','{}')",
            [(f"module:{p}", p) for p in parts],
        )
        db.execute("UPDATE element SET part='other' WHERE path='src/app/provider/api.py'")
        db.execute(
            "INSERT INTO access_conformance(rule,source_component,target_component,verdict,"
            "fact_id,observed_binding,evidence_json) VALUES "
            "('REQUIRES','reader','provider','covered','SITE-1','lib:run',?)",
            (json.dumps(evidence),),
        )
        db.executemany(
            "INSERT INTO gap(id,kind,part,subject,reason,body_json) "
            "VALUES (?,'example',?,'','gap',?)",
            [(p, p, '{"evidence_ids":["EVD-1"]}') for p in ("native", "other")],
        )
    args = {"consumer": "reader", "provider": "provider"}
    for compact in (False, True):
        review = query(snapshot, tmp_path, "relationship_review", args | {"compact": compact})
        (site,) = review["observed_accesses"]
        assert site["kind"] == "written_access"
        assert site.get("part") == expected
        if expected is None:
            assert review["coverage_gap_count"] == 0
            assert review["unattributed_gap_count"] >= 2
        else:
            assert site["condition"] == "undecided" and site["gap_ids"] == [expected]
            assert review["coverage_gap_count"] == 1


def test_review_scope_rejects_conflicts_and_keeps_raw_imports_secondary(
    snapshot: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.explorer.review import relationships as explorer_review
    from archkeel.explorer.review.sites import ReviewSites

    raw = {"source_component": "consumer", "target_component": "provider", "kind": "import"}
    sites = ReviewSites([raw], {}, None, frozenset({"consumer"}))
    monkeypatch.setattr(explorer_review, "_collect_sites", lambda *args, components: sites)
    monkeypatch.setattr(explorer_review, "_scoped_findings", lambda *args: [])
    selection = explorer_review._ReviewScope("", "", "", None, False, "", "", True, False)
    identity = {"verification_mode": "current", "verification_evidence_present": False}
    with sqlite3.connect(snapshot) as db:
        base, accesses, _, units = explorer_review._review_scope_data(
            db, identity, {}, selection, 50
        )
        assert accesses == []
        assert base["import_observations"] == 1
        assert units.import_statements is None and units.imported_names is None
        monkeypatch.setattr(explorer_review, "load_access_conformance", lambda *args: [])
        identity["verification_evidence_present"] = True
        base, accesses, _, units = explorer_review._review_scope_data(
            db, identity, {}, selection, 50
        )
        assert accesses == []
        assert base["import_observations"] == 1
        assert units.call_sites == 0
        row = {
            "rule": "REQUIRES",
            "source_component": "consumer",
            "target_component": "provider",
            "fact_id": "F",
            "observed_binding": "pkg:first",
        }
        monkeypatch.setattr(
            explorer_review,
            "load_access_conformance",
            lambda *args: [row, row | {"observed_binding": "pkg:second"}],
        )
        with pytest.raises(ValueError, match="conflicting bindings"):
            explorer_review._review_scope_data(db, identity, {}, selection, 50)


def test_review_resolves_element_ids_before_matching_sites_and_grants(
    snapshot: Path, tmp_path: Path
) -> None:
    pair = {"consumer": "consumer", "provider": "provider"}
    named = query(snapshot, tmp_path, "relationship_review", pair)
    assert named["contract_grants"] and named["observed_accesses"] and named["findings"]
    by_id = query(
        snapshot, tmp_path, "relationship_review", {k: "component:" + v for k, v in pair.items()}
    )
    assert by_id == named


def test_compact_access_keeps_two_rules_on_one_fact_and_the_granted_peer(
    snapshot: Path, tmp_path: Path
) -> None:
    pair = {"consumer": "consumer", "provider": "provider"}
    with sqlite3.connect(snapshot) as db:
        # Keep the declared spelling even when the file has a different measured name.
        db.execute(
            """UPDATE element SET body=json_set(
                   body,'$.public',json_array('pkg.api','app.provider.api'))
               WHERE id='component:provider'"""
        )
    full = query(snapshot, tmp_path, "relationship_review", pair)
    compact = query(snapshot, tmp_path, "relationship_review", pair | {"compact": True})
    assert compact["compact"] is True and "dependency_rules" not in compact
    assert compact["coverage"] == full["coverage"]
    assert compact["coverage_gap_count"] == len(full["coverage_gaps"])
    assert compact["contract_grants"] == full["contract_grants"]
    assert compact["provider_public_modules"] == [
        {"name": "pkg.api", "observed": False},
        {"name": "app.provider.api", "observed": True},
    ]
    assert compact["condition_counts"] == full["condition_counts"]
    assert compact["finding_count"] == compact["matched_finding_count"] == 2
    assert len(json.dumps(compact)) < len(json.dumps(full))
    allowed, private = sorted(compact["observed_accesses"], key=lambda site: site["symbol"])
    assert {row["fact_id"]: row["binding"] for row in compact["observed_accesses"]} == {
        row["fact_id"]: row["binding"] for row in full["observed_accesses"]
    }
    assert allowed["grant_id"] == full["contract_grants"][0]["id"]
    assert allowed["granted_operation"] == "api.allowed"
    assert allowed["condition"] == "covered"
    assert private["condition"] == "uncovered"
    assert private["target_module"] == "app.provider.api"
    assert private["target_path"] == "src/app/provider/api.py"
    assert {row["rule"] for row in private["findings"]} == {"PRIVATE", "REQUIRES"}
    assert private["findings"] == [
        {key: f[key] for key in ("id", "rule", "cause", "contract_declaration")}
        for f in full["findings"]
        if private["fact_id"] in f["fact_ids"]
    ]
    assert private["fact_id"] != allowed["fact_id"]
    assert private["evidence_ids"] == allowed["evidence_ids"]
    for row in (allowed, private):
        reference = row["locations"][0]["reference"]
        source = query(snapshot, tmp_path, "source", {"reference": reference})
        assert source["path"] == "src/app/consumer/use.py"


def test_compact_cursor_is_scoped_to_projection_and_operation(
    snapshot: Path, tmp_path: Path
) -> None:
    args = {
        "provider": "provider",
        "compact": True,
        "limit": 1,
        "interface_operation": "api.allowed",
    }
    page = query(snapshot, tmp_path, "relationship_review", args)
    assert page["interface_operation_status"] == "matched"
    resume = page["drilldown"]["observed_accesses"]["args"]
    assert resume["compact"] is True and resume["cursor"] == page["next_cursor"]
    end = query(snapshot, tmp_path, "relationship_review", resume)
    assert end["next_cursor"] is None
    assert page["observed_accesses"][0]["fact_id"] != end["observed_accesses"][0]["fact_id"]
    for changed in ({"compact": False}, {"interface_operation": ""}, {"consumer": "consumer"}):
        with pytest.raises(ValueError, match="cursor"):
            query(snapshot, tmp_path, "relationship_review", resume | changed)
    with pytest.raises(ValueError, match="invalid compact"):
        query(snapshot, tmp_path, "relationship_review", args | {"compact": "maybe"})


def test_verdict_page_shapes_each_finding_once_and_keeps_only_shown_rationales(
    snapshot: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.explorer.verification import verdict as explorer_verdict

    with sqlite3.connect(snapshot) as db:
        # Each finding fits on its own. The two rows and their rule texts exceed the page.
        db.execute(
            "UPDATE violation SET body_json=json_set(body_json,'$.rationale',?)", ("é" * 900,)
        )
        db.execute("UPDATE rationale SET text=?", ("𐍈" * 300,))
    seen = []
    original = explorer_verdict.present_finding

    def track(db, item, *, cache):
        seen.append(item["id"])
        return original(db, item, cache=cache)

    monkeypatch.setattr(explorer_verdict, "present_finding", track)
    first = query(snapshot, tmp_path, "findings", {"limit": 100})
    assert len(seen) == len(set(seen)) == first["total"] == 2
    assert len(first["items"]) == 1 and first["truncated"]
    assert not first["items"][0].get("detail_truncated")
    assert set(first["rationales"]) == {first["items"][0]["rule"]}
    second = query(snapshot, tmp_path, "findings", {"cursor": first["next_cursor"]})
    assert len(second["items"]) == 1 and not second["truncated"]
    assert not second["items"][0].get("detail_truncated")
    assert second["next_cursor"] is None and first["items"] != second["items"]
    assert all(len(json.dumps(p).encode()) <= 16 * 1024 for p in (first, second))


def test_review_does_not_drop_late_coverage_gaps_before_classification(
    snapshot: Path, tmp_path: Path
) -> None:
    args = {"consumer": "consumer", "provider": "provider"}
    with sqlite3.connect(snapshot) as db:
        # Only the last row cites the granted site. Earlier gaps concern the same module.
        db.execute("DELETE FROM gap")
        evidence = db.execute(
            "SELECT re.evidence_id FROM relation r "
            "JOIN relation_evidence re ON re.relation_id=r.id "
            "WHERE r.kind='import_site' AND json_extract(r.body,'$.symbol')='allowed' "
            "ORDER BY re.seq LIMIT 1"
        ).fetchone()[0]
        assert evidence
        reason = "Incomplete evidence." * 12
        subject = "app.consumer.use"
        db.executemany(
            "INSERT INTO gap(id,kind,subject,reason,body_json) VALUES (?,'example',?,?,?)",
            [
                (
                    f"{i:08d}",
                    subject,
                    reason,
                    json.dumps(
                        {
                            "subjects": [subject],
                            "evidence_ids": [evidence] if i == 100 else [],
                            "reason": reason,
                        }
                    ),
                )
                for i in range(101)
            ],
        )
    compact = query(snapshot, tmp_path, "relationship_review", args | {"compact": True})
    assert compact["coverage_gap_count"] == 101
    assert compact["drilldown"]["coverage_gaps"]["operation"] == "unknowns"
    granted = next(site for site in compact["observed_accesses"] if site["symbol"] == "allowed")
    assert granted["condition"] == "undecided" and granted["gap_ids"] == ["00000100"]
    full = query(snapshot, tmp_path, "relationship_review", args)
    assert len(json.dumps(full).encode()) <= 16 * 1024
    assert full["drilldown"]["coverage_gaps"]["total"] == 101
    assert full["condition_counts"] == compact["condition_counts"]


def test_compact_names_the_remaining_evidence_when_no_fact_matches(
    snapshot: Path, tmp_path: Path
) -> None:
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "UPDATE violation SET body_json=json_set(body_json,'$.fact_ids',json_array('other'))"
        )
    pair = {"consumer": "consumer", "provider": "provider"}
    page = query(snapshot, tmp_path, "relationship_review", pair | {"compact": True})
    assert page["finding_count"] == 2 and page["matched_finding_count"] == 0
    assert all("findings" not in site for site in page["observed_accesses"])
    assert page["drilldown"]["findings"]["args"] == pair
    assert page["drilldown"]["findings"]["operation"] == "findings"


def test_unknowns_query_does_not_decode_the_verification_view(
    snapshot: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "UPDATE verification_summary SET premise='Scope A',verdict_view_json=?",
            (json.dumps({"published": {"unused": "x" * 150_000}}),),
        )
    decode = json.loads

    def bounded(text):
        assert len(text) < 150_000
        return decode(text)

    monkeypatch.setattr(json, "loads", bounded)
    page = query(snapshot, tmp_path, "unknowns", {})
    assert page["scope_premise"]["text"] == "Scope A"


@pytest.mark.parametrize(
    "extra,display,module",
    [
        ({"targets": ["app.provider.api.allowed", "app.consumer.use.other"]}, None, None),
        ({"targets": ["app.consumer.use.other", "app.provider.api.allowed"]}, None, None),
        ({"targets": ["app.provider.api.allowed"]}, None, None),
        ({"target_owner": "module:app.provider.api"}, None, None),
        ({}, "app.provider.api", None),
        ({"target_module": "app.provider.api"}, None, "app.provider.api"),
    ],
)
def test_call_without_endpoint_keeps_evidence_without_selecting_a_provider(
    snapshot: Path,
    tmp_path: Path,
    extra: dict[str, object],
    display: str | None,
    module: str | None,
) -> None:
    body = {"source_module": "app.consumer.use", "expression": "run", "evidence_ids": ["EVD-open"]}
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO relation(id,source,kind,resolution,fact_id,target_name,body) "
            "VALUES ('open','module:app.consumer.use','call','unresolved','CALL-open',?,?)",
            (display, json.dumps(body | extra)),
        )
    review = query(snapshot, tmp_path, "relationship_review", {"consumer": "consumer"})
    (site,) = review["unresolved_sites"]
    assert site["fact_id"] == "CALL-open" and site["evidence_ids"] == ["EVD-open"]
    assert site["condition"] == "undecided"
    assert site["target_module"] == module and site["target_component"] is None
    assert site["symbol"] == "run"
    assert site["binding"] == (f"{module}:run" if module else "run")
    pair = query(snapshot, tmp_path, "relationship_review", {"provider": "provider"})
    assert all(row["relation_id"] != "open" for row in pair["observed_accesses"])
    for component in ("consumer", "provider"):
        scoped = query(snapshot, tmp_path, "relationship_review", {"component": component})
        ids = {row["fact_id"] for row in scoped["unresolved_sites"]}
        assert ("CALL-open" in ids) == (component == "consumer")


def test_call_uses_linked_definition_even_when_candidates_disagree(
    snapshot: Path, tmp_path: Path
) -> None:
    body = {"targets": ["app.consumer.use.other"], "expression": "run"}
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,target_name,body) "
            "SELECT 'linked','module:app.consumer.use',id,'call','resolved','CALL-linked',name,? "
            "FROM element WHERE name='app.provider.api.allowed' AND kind='function'",
            (json.dumps(body),),
        )
    review = query(snapshot, tmp_path, "relationship_review", {"provider": "provider"})
    (call,) = [row for row in review["observed_accesses"] if row["kind"] == "call"]
    assert call["target_component"] == "provider" and call["target_module"] == "app.provider.api"
    assert call["binding"] == "app.provider.api:allowed"
