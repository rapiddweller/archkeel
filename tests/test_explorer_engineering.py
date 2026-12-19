# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the shared engineering review against the immutable Explorer snapshot."""

import hashlib
import json
import sqlite3
from pathlib import Path
from unittest.mock import Mock

import pytest
from review_measurement_fixture import measured_snapshot
from studio_dataset import _new_studio_store
from test_explorer_atlas import atlas_snapshot

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.review import engineering as explorer_engineering
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import Basis, Finding, finding_row_body


def _review(path: Path, **args: object):
    return query(path, path.parent, "engineering_review", args)


def _finding(rule: str, fid: str | None, *places: tuple[str, int]) -> Finding:
    return Finding(
        rule,
        "foo",
        None,
        Basis.PROVEN,
        ("flat-0",),
        canonical={
            "id": fid,
            "source": "foo",
            "locations": [{"path": path, "line": line} for path, line in places],
        },
    )


def _snapshot(root: Path, name: str, findings: tuple[Finding, ...], schema: str) -> Path:
    path = root / name
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, root, verified=True)
        db.execute(
            "UPDATE snapshot_meta SET built_at_head=?, decision_key='c', evidence_key=?",
            ("a" * 40, name),
        )
        db.execute("UPDATE verification_summary SET status='FAIL',exit_code=1")
        for component in ("flat-0", "flat-1"):
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',"
                "'system','{}')",
                (f"component:{component}", component),
            )
        for rule, kind in (("R", "signature_conformity"), ("W", "windows_accepted")):
            db.execute(
                "INSERT INTO rule_verdict(id,kind,status,body_json) VALUES (?,?,'FAIL',?)",
                (rule, kind, json.dumps({"rule": rule, "kind": kind, "status": "FAIL"})),
            )
        for index, finding in enumerate(findings):
            body = finding_row_body(finding)
            db.execute(
                "INSERT INTO violation(id,rule,finding_id,status,body_json) VALUES (?,?,"
                "?,'FAIL',?)",
                (f"{index:08d}", finding.rule, body.get("id"), json.dumps(body)),
            )
    return path


def test_review_ranks_files_once_per_finding_and_keeps_unlocated(
    tmp_path: Path, native_schema: str
) -> None:
    findings = (
        _finding("R", "F1", ("b.rs", 5), ("a.rs", 4), ("a.rs", 5)),
        _finding("W", None, ("a.rs", 7)),
        _finding("W", None, ("a.rs", 8)),
        _finding("R", "F2"),
    )
    snap = _snapshot(tmp_path, "one", findings, native_schema)
    page = _review(snap, limit=1)
    assert page["total"] == 2 and page["truncated"] and page["unlocated"] == 1
    assert page["verified"] and page["freshness"] == "unknown"
    first = page["items"][0]
    assert (first["path"], first["line"], first["count"], first["id"]) == ("a.rs", 4, 3, "F1")
    assert first["source_reference"] is None and "Q11" in first["question_ids"]
    assert _review(snap, limit=1, cursor=page["next_cursor"])["items"][0]["path"] == "b.rs"
    assert _review(snap, component="flat-1")["total"] == 0
    assert _review(snap, question="Q11")["items"][0]["count"] == 1
    assert _review(snap, question="Q02")["status"] == "not_available"
    assert _review(snap, question="Q16")["status"] == "not_available"
    assert _review(snap, rule="W")["items"][0]["count"] == 2
    for args in ({"view": "dependencies"}, {"rule": "W"}, {"component": "flat-0"}):
        with pytest.raises(ValueError, match="cursor"):
            _review(snap, cursor=page["next_cursor"], **args)
    with pytest.raises(ValueError, match="cursor"):
        _review(_snapshot(tmp_path, "two", findings, native_schema), cursor=page["next_cursor"])
    with pytest.raises(ValueError, match="snapshot"):
        _review(snap, snapshot="two")
    with pytest.raises(ValueError, match="rule"):
        _review(snap, rule="missing")


def test_finding_indexes_assessed_sites_without_guessing_a_part(
    tmp_path: Path, native_schema: str
) -> None:
    assessed = tmp_path / "shared.py"
    assessed.write_text("# sample\nvalue = 1\n")
    (tmp_path / "unassessed.py").write_text("# outside the scan\n")
    finding = _finding("R", "F1", ("shared.py", 2), ("unassessed.py", 1))
    snap = _snapshot(tmp_path, "shared", (finding,), native_schema)
    with sqlite3.connect(snap) as db:
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            (assessed.name, hashlib.sha256(assessed.read_bytes()).hexdigest()),
        )
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,2)",
            (location_reference(assessed.name, 2),),
        )
        for index, part in enumerate(("main", "other")):
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,path,body) VALUES (?,?,"
                "'module',?,?,?,?)",
                (
                    f'module@["{part}","shared"]',
                    "shared",
                    f"component:flat-{index}",
                    part,
                    "shared.py",
                    json.dumps({"path": "shared.py", "part": part}),
                ),
            )
    shared, unassessed = _review(snap)["items"]
    assert shared["path"] == assessed.name and "module" not in shared
    assert unassessed["source_reference"] is None
    args = {"reference": shared["source_reference"]}
    excerpt = query(snap, tmp_path, "source", args)
    assert excerpt["line"] == 2 and excerpt["lines"][1] == "value = 1"
    assessed.write_text("changed")
    with pytest.raises(ValueError, match="source changed"):
        query(snap, tmp_path, "source", args)


def test_review_shrinks_pages_without_losing_or_repeating_a_row(
    tmp_path: Path, native_schema: str
) -> None:
    paths = [f"{i:02}-{'é' * 200}.py" for i in range(25)]
    snap = _snapshot(
        tmp_path, "many", tuple(_finding("R", None, (p, 1)) for p in paths), native_schema
    )
    seen = []
    cursor = ""
    for _ in paths:
        page = _review(snap, limit=25, cursor=cursor)
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        assert page["items"] and page["total"] == 25
        seen.extend(row["path"] for row in page["items"])
        assert page["truncated"] == bool(page["next_cursor"])
        if not (cursor := page["next_cursor"]):
            break
    assert seen == paths


def test_review_preserves_direction_and_partial_scope(tmp_path: Path, native_schema: str) -> None:
    snap = atlas_snapshot(tmp_path, native_schema, 4)
    page = _review(snap, view="dependencies")
    assert page["partial_scope"] and page["capped_evidence"]
    assert [row["count"] for row in page["items"]] == [5, 4, 3]
    assert page["items"][-1] == {
        "consumer": "flat-1",
        "provider": "flat-0",
        "count": 3,
        "covered": 1,
        "undecided": 1,
    }
    assert _review(snap, view="dependencies", component="flat-0")["total"] == 2
    first = _review(snap)["items"][0]
    assert first["path"] == "src/m1.py" and first["module"] == "module:m1"
    with pytest.raises(ValueError):
        _review(snap, view="dependencies", rule="R")
    with pytest.raises(ValueError):
        _review(snap, view="missing")
    with pytest.raises(ValueError):
        _review(snap, limit=26)


def test_discovery_keeps_measurements_separate_from_verification(
    tmp_path: Path, native_schema: str
) -> None:
    snap = measured_snapshot(tmp_path, native_schema, measured=True)
    assert _review(snap)["status"] == "not_available"
    page = _review(snap, view="coupling")
    assert not page["verified"] and page["unavailable"] == 0
    item = page["items"][0]
    assert item["component"] == "io" and item["path"] == "reader.py"
    assert item["count"] == 30 and item["lower_bound"]
    surface = _review(snap, view="surface")
    assert surface["items"][0]["count"] == 0 and surface["unavailable"] == 0
    empty = measured_snapshot(tmp_path, native_schema, measured=False, name="missing")
    for view in ("coupling", "surface"):
        page = _review(empty, view=view)
        assert page["unavailable"] == 1 and page["items"] == []


def test_review_uses_published_metrics_for_an_unfamiliar_language(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = measured_snapshot(tmp_path, native_schema, measured=True, path="reader.example")
    with sqlite3.connect(snapshot) as db:
        db.execute("UPDATE element SET language='example' WHERE id='module:reader'")
    page = _review(snapshot, view="coupling")
    assert page["unavailable"] == 0
    assert [(row["path"], row["count"]) for row in page["items"]] == [("reader.example", 30)]


@pytest.mark.parametrize("status", ["UNKNOWN", "PASS"])
def test_no_located_findings_does_not_decide_a_question(
    tmp_path: Path, status: str, native_schema: str
) -> None:
    snap = _snapshot(tmp_path, "empty", (), native_schema)
    with sqlite3.connect(snap) as db:
        db.execute("UPDATE verification_summary SET status=?", (status,))
        db.execute("DELETE FROM rule_verdict")
        for key in ("A", "B"):
            body = {"rule": key, "kind": "no_component_cycles", "status": status}
            db.execute(
                "INSERT INTO rule_verdict(id,kind,status,body_json) VALUES (?,?,?,?)",
                (key, body["kind"], status, json.dumps(body)),
            )
    page = _review(snap, question="Q16")
    assert page["total"] == 0
    assert page["check_status_counts"] == {status: 2}
    assert _review(snap, question="Q16", rule="A")["check_status_counts"] == {status: 1}
    prompt = query(
        snap,
        tmp_path,
        "engineering_review",
        {"view": "catalog", "question": "Q16"},
        fingerprint=lambda: pytest.fail("The catalog must only read the snapshot"),
    )
    assert prompt["check_status_counts"] == {status: 2}
    assert "rules" in prompt["items"][0]["tools"]


def test_pages_reuse_rankings_and_atlas_but_never_reply_data(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    path = atlas_snapshot(tmp_path, native_schema, size=6)
    cache = ProjectionCache()
    expected_first = _review(path, limit=1)
    read_atlas = Mock(wraps=explorer_engineering.read_atlas)
    rank_files = Mock(wraps=explorer_engineering._files)
    monkeypatch.setattr(explorer_engineering, "read_atlas", read_atlas)
    monkeypatch.setattr(explorer_engineering, "_files", rank_files)

    def review(**args):
        return query(path, tmp_path, "engineering_review", args, verification_cache=cache)

    first = review(limit=1)
    first["items"][0]["question_ids"].append("invalid")
    first["check_status_counts"]["PASS"] = 100
    assert review(limit=1) == expected_first
    second = review(limit=2, cursor=first["next_cursor"])
    assert [item["path"] for item in second["items"]] == ["src/m12.py", "src/m23.py"]
    directions = review(view="dependencies", limit=1)
    assert review(view="dependencies", cursor=directions["next_cursor"])["items"][0]["count"] == 6
    atlas = query(path, tmp_path, "atlas", {}, verification_cache=cache)
    assert atlas["total_violations"] == 1
    atlas["currents"].clear()
    assert len(query(path, tmp_path, "atlas", {}, verification_cache=cache)["currents"]) == 5
    read_atlas.assert_called_once()
    rank_files.assert_called_once()

    # With four resident rankings, the fifth selector evicts the oldest one.
    for i in range(3):
        review(component=f"flat-{i}")
    assert review(limit=1) == expected_first
    assert rank_files.call_count == 5
    read_atlas.assert_called_once()


def test_rankings_bind_filters_and_file_identity_and_refresh_tree_state(
    tmp_path: Path, native_schema: str
) -> None:
    path = _snapshot(
        tmp_path,
        "one",
        (_finding("R", "r", ("f.py", 1)), _finding("W", "w", ("g.py", 2))),
        native_schema,
    )
    cache = ProjectionCache()

    def review(current=None, **args):
        return query(
            path, tmp_path, "engineering_review", args, current=current, verification_cache=cache
        )

    first = review(limit=1)
    assert first["freshness"] == "unknown"
    second = review(SnapshotIdentity("a" * 40, "c", "one"), cursor=first["next_cursor"])
    assert second["freshness"] == "fresh" and second["items"][0]["path"] == "g.py"
    assert review(question="Q11")["total"] == 1
    assert review(rule="W")["items"][0]["path"] == "g.py"
    assert review(component="flat-1")["total"] == 0
    assert review(question="Q02")["status"] == "not_available"
    with pytest.raises(ValueError, match="cursor"):
        review(question="Q11", cursor=first["next_cursor"])
    replacement = _snapshot(
        tmp_path,
        "two",
        (_finding("R", "next", ("changed.py", 1)), _finding("W", "later", ("other.py", 2))),
        native_schema,
    )
    replacement.replace(path)
    with pytest.raises(ValueError, match="cursor"):
        review(cursor=first["next_cursor"])
    assert review()["items"][0]["path"] == "changed.py"
