# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The `verification` query reads the key of the stored frame: real core, snapshot, query.

Nothing in the query counts or decides: the counts, the findings and the gaps are the words of the
core. A snapshot is `current` only while its inputs match the tree; a snapshot of a Discovery has
no verdict. Not claimed: the pages of the Studio view (the view tests read the same reply).
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_explorer_verdict import ENTITIES, EVAL_LINE, _plants, _scan

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity

WORDS = {"PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL"}


def _both(core: Path, cache: Path):
    """A shop with proven violations and an unmeasured `eval`: a FAIL beside an UNKNOWN."""
    files = _plants()
    files[ENTITIES] = files[ENTITIES] + EVAL_LINE
    return _scan(core, cache, files)


def _pages(scan, limit: int) -> tuple[dict, dict[str, list]]:
    """The first page and every row of every list, read page by page."""
    rows: dict[str, list] = {
        "findings": [],
        "gaps": [],
        "unknown": [],
        "premises": [],
        "rules": [],
    }
    first = None
    cursor = ""
    while True:
        page = scan.ask("verification", limit=limit, cursor=cursor)
        first = first or page
        for name in rows:
            rows[name] += page["verification"][name]
        cursor = page["next_cursor"]
        if cursor is None:
            return first, rows


def test_a_fail_beside_an_unknown_shows_both_and_the_counts_are_the_core_words(
    release_core: Path, tmp_path: Path
) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        reply, rows = _pages(scan, 200)
    verification = reply["verification"] | rows
    assert reply["kind"] == "current" and verification["kind"] == "current"
    assert verification["status"] == "FAIL"
    counts = verification["counts"]
    assert set(counts) == WORDS and counts["FAIL"] >= 1 and counts["UNKNOWN"] >= 1
    assert verification["findings_count"] == len(verification["findings"]) >= 1
    assert all(row["status"] == "FAIL" and row["locations"] for row in verification["findings"])
    assert verification["unknown"], "the unmeasured part is listed, not hidden in the FAIL"
    assert {row["rule"] for row in verification["unknown"]}.isdisjoint(
        {row["rule"] for row in verification["findings"]}
    ) or counts["UNKNOWN"] >= 1
    assert verification["declared_rules_count"] >= 1
    assert verification["builtin_checks_count"] >= 1
    assert verification["evaluated_rules_count"] == sum(counts.values())
    rules_by_id = {row["id"]: row for row in verification["rules"]}
    assert all(row["origin"] in {"declared", "built_in"} for row in rules_by_id.values())
    assert rules_by_id["WINDOWS-ACCEPTED"]["origin"] == "built_in"
    assert rules_by_id["FIXED-RUNTIME-LOAD"]["origin"] == "built_in"
    assert rules_by_id["DEP-MODEL-NO-STORE"]["origin"] == "declared"


def test_authoritative_counts_stay_verbatim_on_every_paginated_page(
    release_core: Path, tmp_path: Path
) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        first = scan.ask("verification", limit=1, cursor="")["verification"]
        full = scan.ask("verification", limit=200, cursor="")["verification"]
    assert len(first["rules"]) == 1 < full["evaluated_rules_count"]
    for key in (
        "declared_rules_count",
        "builtin_checks_count",
        "evaluated_rules_count",
        "counts",
        "findings_count",
        "gaps_count",
        "shared_window_gap_ids",
        "undecided_accesses",
        "undecided_evidence_ids",
        "applied_premises",
    ):
        assert first[key] == full[key], key


def test_every_gap_row_keeps_its_reason_and_the_count_is_the_one_of_the_core(
    release_core: Path, tmp_path: Path
) -> None:
    """Replaces the companion file of the retired page: the gap records stay whole in the result."""
    with _both(release_core, tmp_path / "cache") as scan:
        rows: list[dict] = []
        cursor = ""
        while True:
            page = scan.ask("verification", limit=5, cursor=cursor)
            rows += page["verification"]["gaps"]
            cursor = page["next_cursor"]
            if cursor is None:
                break
        stated = page["verification"]["gaps_count"]
    assert stated == len(rows) >= 1
    assert all(row["reason"] and row["source"] in {"collection", "contract"} for row in rows)
    assert len({row["id"] for row in rows}) == len(rows)


def test_the_rationale_of_each_named_rule_is_the_one_the_frame_publishes(
    release_core: Path, tmp_path: Path
) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        reply = scan.ask("verification", limit=200)
    named = {row["rule"] for row in reply["verification"]["findings"]}
    # A built-in rule (`WINDOWS-ACCEPTED`) has no rationale in the frame: none is made up.
    stated = named - {"WINDOWS-ACCEPTED", "FIXED-RUNTIME-LOAD"}
    assert stated and set(reply["rationales"]) >= stated
    assert not {"WINDOWS-ACCEPTED"} & set(reply["rationales"])
    assert all(isinstance(text, str) and text for text in reply["rationales"].values())


def test_the_rows_are_paged_by_the_cursor_without_a_gap_or_a_repeat(
    release_core: Path, tmp_path: Path
) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        _, wide = _pages(scan, 200)
        _, narrow = _pages(scan, 1)
    assert wide["findings"] and narrow == wide


def test_a_changed_tree_makes_the_snapshot_historical(release_core: Path, tmp_path: Path) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        (scan.root / ENTITIES).write_text("# changed after the scan\n", encoding="utf-8")
        reply = scan.ask("verification")
    assert reply["kind"] == "historical" and reply["verification"]["kind"] == "historical"
    assert reply["freshness"] == "stale"


def test_a_snapshot_without_a_current_identity_is_never_called_current(
    release_core: Path, tmp_path: Path
) -> None:
    with _both(release_core, tmp_path / "cache") as scan:
        reply = query(scan.snapshot, scan.root, "verification", {}, current=None)
    assert reply["kind"] == "historical"


def test_discovery_has_no_verdict(tmp_path: Path, native_schema: str) -> None:
    from studio_dataset import layered_snapshot

    snapshot = layered_snapshot(
        tmp_path, native_schema, ["Edge", "Core"], 2, part=False, verified=False
    )
    reply = query(snapshot, tmp_path, "verification", {}, current=SnapshotIdentity("a", "b", "c"))
    assert reply["kind"] == "discovery" and reply["verification"] is None


def test_located_finding_resolves_multipart_module_element_and_refuses_ambiguous(
    native_schema: str,
) -> None:
    """Multi-part system snapshots store modules as module@["<part>","<name>"]."""
    import sqlite3

    from archkeel.explorer.verification.finding import located_finding

    with sqlite3.connect(":memory:") as db:
        db.executescript(native_schema)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,'system','{}')",
            [
                ('module@["shell","archkeel.cli"]', "archkeel.cli", "module"),
                ('component@["shell","cli"]', "cli", "component"),
                ('module@["part_a","shared.mod"]', "shared.mod", "module"),
                ('module@["part_b","shared.mod"]', "shared.mod", "module"),
            ],
        )
        unique = located_finding(
            db,
            {"source": "archkeel.cli", "source_component": "cli", "target_component": None},
        )
        assert isinstance(unique, dict)
        assert unique["source_module_element"] == 'module@["shell","archkeel.cli"]'
        assert unique["source_element"] == 'component@["shell","cli"]'

        # Negative control: ambiguous module name across two parts never guesses.
        ambiguous = located_finding(
            db,
            {"source": "shared.mod", "source_component": None, "target_component": None},
        )
        assert isinstance(ambiguous, dict)
        assert ambiguous["source_module_element"] is None


def test_gap_source_uses_the_index_and_order_preserves_every_row(
    tmp_path: Path, native_schema: str
) -> None:
    import sqlite3

    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    from archkeel.explorer.records.locations import location_reference

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    path = "scanned.txt"
    reference = location_reference(path, 1)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("INSERT INTO source_file(file_id,path,digest) VALUES (1,?,'digest')", (path,))
        db.execute("INSERT INTO location(ref_id,file_id,line) VALUES (?,1,1)", (reference,))
    gaps = [
        {"id": "no-location"},
        {"id": "mixed", "locations": [{"path": path, "line": 2}, {"path": path, "line": 1}]},
        {
            "id": "unindexed",
            "locations": [{"path": path, "line": 3}],
            "source_references": [reference],
        },
        {"id": "empty", "locations": []},
    ]
    payload = _verification_payload(status="UNKNOWN") | {"gaps": gaps, "gaps_count": len(gaps)}
    _with_verification_rows(scan, payload)
    stored = scan.ask("verification")["verification"]["gaps"]
    assert [row["id"] for row in stored] == [row["id"] for row in gaps]
    ordered = []
    cursor = ""
    while True:
        answer = scan.ask("verification", gap_order="located_first", cursor=cursor, limit=1)
        verification = answer["verification"]
        assert verification["status"] == "UNKNOWN" and verification["gaps_count"] == len(gaps)
        ordered.extend(verification["gaps"])
        cursor = answer["next_cursor"]
        if cursor is None:
            break
    assert ordered == [stored[1], stored[2], stored[0], stored[3]]
    assert ordered[0]["source_references"] == [None, reference]
    assert all("source_references" not in row for row in ordered[1:])


def test_shared_diagnostic_keeps_each_import_path_across_pages(
    tmp_path: Path, native_schema: str
) -> None:
    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    gaps = [
        {"source": "collection", "kind": kind, "detail": detail, "id": key, "reason": route}
        for key, kind, detail, route in [
            ("a", "resolve", "pkg:2:4", "via index"),
            ("b", "resolve", "pkg:2:5", "via index"),
            ("c", "resolve", "pkg:2:4", "via alias"),
            ("d", "other", "pkg:2:4", "via index"),
            ("e", "resolve", None, "via index"),
            ("f", "resolve", None, "via index"),
        ]
    ]
    _with_verification_rows(scan, _verification_payload(status="UNKNOWN") | {"gaps": gaps})
    _, rows = _pages(scan, 1)
    found = rows["gaps"]
    assert [r["reason"] for r in found] == [r["reason"] for r in gaps]
    assert [r.get("diagnostic_group") for r in found] == ["a", None, "a", None, None, None]
    assert found[0]["diagnostic_total"] == found[2]["diagnostic_total"] == 2


@pytest.mark.parametrize(("second", "complete"), [("B", True), ("C", True), ("C", False)])
def test_scope_reasons_keep_their_rule_and_inventory_state(
    tmp_path, native_schema, second, complete
):
    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    payload = _verification_payload(status="UNKNOWN") | {"scope": "first gap"}
    _with_verification_rows(scan, payload)
    assert "scope_holds" not in scan.ask("verification")["verification"]
    reasons = [
        {"kind": "other", "cause": "first gap"},
        {
            "kind": "scoped_gaps",
            "id": second,
            "cause": "second gap",
            "link": {"kind": "door", "rule": "PRIVATE"},
        },
    ]
    inventory = {"count": 2, "complete": complete, "holds": reasons}
    _with_verification_rows(scan, payload | {"scope_holds": {"INVENTORY": inventory}})
    first = scan.ask("verification", limit=1)
    assert first["next_cursor"].endswith(":1")
    last = scan.ask("verification", limit=1, cursor=first["next_cursor"])
    for page, reason in zip((first, last), reasons, strict=True):
        result = page["verification"]
        assert result["status"] == "UNKNOWN" and result["scope"] == "first gap"
        assert result["scope_holds"] == {"INVENTORY": inventory | {"holds": [reason]}}
    assert last["next_cursor"] is None


def test_verification_reads_only_the_requested_access_rows(tmp_path, native_schema):
    import sqlite3

    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    from archkeel.explorer.query.projections import SnapshotProjections
    from archkeel.explorer.verification.results import read_verification

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    _with_verification_rows(scan, _verification_payload(status="UNKNOWN"))
    seen = []

    def track_access(cursor, row):
        if any(column[0] == "observed_binding" for column in cursor.description):
            seen.append(row)
        return row

    with sqlite3.connect(scan.snapshot) as db:
        db.executemany(
            "INSERT INTO access_conformance(rule,source_component,target_component,"
            "verdict,fact_id,evidence_json) VALUES ('R','A','B','covered',?,'[]')",
            ((f"site-{i}",) for i in range(10_001)),
        )
        db.row_factory = track_access
        projection = SnapshotProjections().verification(db)
        for cursor in ("-1", "0:-1", str(2**63), f"0:{2**63}"):
            with pytest.raises(ValueError, match="invalid verification cursor"):
                read_verification(
                    db,
                    tmp_path,
                    {"cursor": cursor},
                    scan.snapshot.stem,
                    None,
                    projection=projection,
                )
        assert not seen
        first = read_verification(
            db, tmp_path, {"limit": 1}, scan.snapshot.stem, None, projection=projection
        )
        scope = first["next_cursor"].partition(":")[0]
        seen.clear()
        rows = ("-1", "0.-1", "0.", str(2**63), f"0.{2**63}")
        for cursor in ("1", ".1", f"{'0' * 16}:1", *(f"{scope}:{row}" for row in rows)):
            with pytest.raises(ValueError, match="stale or invalid verification cursor"):
                read_verification(
                    db,
                    tmp_path,
                    {"cursor": cursor},
                    scan.snapshot.stem,
                    None,
                    projection=projection,
                )
        assert not seen
        for start, following in [(0, "1"), (1, "2"), (10_000, None)]:
            answer = read_verification(
                db,
                tmp_path,
                {"limit": 1, "cursor": f"{scope}:{start}"},
                scan.snapshot.stem,
                None,
                projection=projection,
            )
            (item,) = answer["verification"]["access_conformance"]["items"]
            assert item["fact_id"] == f"site-{start}"
            assert answer["next_cursor"] == (following and f"{scope}:{following}")
            assert len(seen) <= 2
            seen.clear()


def test_byte_budget_probes_do_not_repeat_source_lookups(
    tmp_path: Path, native_schema: str
) -> None:
    import sqlite3

    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    from archkeel.explorer.query.projections import SnapshotProjections
    from archkeel.explorer.records.pages import ANSWER_BYTES
    from archkeel.explorer.verification.results import read_verification

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    gaps = [
        {"id": str(i), "reason": "x" * (ANSWER_BYTES // 6), "locations": [{"path": "a", "line": i}]}
        for i in range(1, 10)
    ]
    payload = _verification_payload(status="UNKNOWN") | {"gaps": gaps, "gaps_count": len(gaps)}
    _with_verification_rows(scan, payload)
    statements = []
    with sqlite3.connect(scan.snapshot) as db:
        db.set_trace_callback(statements.append)
        page = read_verification(
            db,
            tmp_path,
            {"limit": 9},
            scan.snapshot.stem,
            None,
            projection=SnapshotProjections().verification(db),
        )
    shown = page["verification"]["gaps"]
    assert 0 < len(shown) < len(gaps) and shown == gaps[: len(shown)]
    lookups = [sql for sql in statements if "FROM location l JOIN source_file sf" in sql]
    assert len(lookups) == len(set(lookups)) == len(gaps)


def test_access_examples_share_indexed_locations_with_mcp(
    tmp_path: Path, native_schema: str
) -> None:
    import sqlite3
    from types import SimpleNamespace

    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    from archkeel.explorer.mcp import server as explorer_mcp
    from archkeel.explorer.records.locations import location_reference

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    path = "scanned.txt"
    reference = location_reference(path, 1)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("INSERT INTO source_file(file_id,path,digest) VALUES (1,?,'digest')", (path,))
        db.execute("INSERT INTO location(ref_id,file_id,line) VALUES (?,1,1)", (reference,))
    cause = {
        "count": 2,
        "example": {"rule": "REQ", "reason": "missing binding", "evidence": ["E1"]},
        "locations": [{"path": path, "line": 1}],
    }
    payload = _verification_payload(status="FAIL") | {
        "undecided_accesses": 2,
        "undecided_evidence_ids": 1,
        "access_causes": [cause],
    }
    _with_verification_rows(scan, payload)
    registered = {}
    server = SimpleNamespace(tool=lambda op: registered.update({op.__name__: op}))
    explorer_mcp._verdict_tools(server, scan.snapshot, tmp_path, scan.fingerprint)
    page = scan.ask("verification", limit=1)["verification"]
    assert registered["verification"](limit=1)["verification"] == page
    assert page["access_causes"] == [cause | {"source_references": [reference]}]
    assert page["undecided_accesses"] == 2 and page["undecided_evidence_ids"] == 1
