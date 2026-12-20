# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that the Explorer overview restates the identity that the core measured."""

import json
import sqlite3
from pathlib import Path

import pytest

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.records.rows import frame_summary
from archkeel.explorer.snapshot.store import open_snapshot, read_snapshot_context
from archkeel.explorer.verification.results import read_windows

HEAD = "a" * 40


def _store(
    db: sqlite3.Connection,
    schema: str,
    *,
    kind: str = "discovery",
    root: Path = Path("."),
    revision: str | None = None,
    digest: str | None = None,
    head: str | None = None,
) -> None:
    db.executescript(schema)
    db.execute(
        "INSERT INTO snapshot_meta(format_version,layer,artifact_kind,evidence_key,"
        "decision_key,root,contract_revision,contract_digest,built_at_head,complete) "
        "VALUES (?,'base',?,'tree','contract',?,?,?,?,1)",
        (CURRENT_STORE_FORMAT, kind, str(root.resolve()), revision, digest, head),
    )


@pytest.mark.parametrize(
    "change",
    [
        "evidence_key=''",
        "evidence_key=x'61'",
        "decision_key=''",
        "decision_key=NULL",
        "decision_key=x'62'",
        "built_at_head=x'63'",
    ],
)
def test_copied_snapshot_rejects_an_invalid_identity(
    tmp_path: Path, native_schema: str, change: str
) -> None:
    path = tmp_path / "copy.sqlite3"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, root=tmp_path)
        db.execute(f"UPDATE snapshot_meta SET {change}")
        assert read_snapshot_context(db) is None
    with pytest.raises(ValueError, match="snapshot identity"), open_snapshot(path):
        pass


def test_verdict_reads_the_revision_without_transferring_the_findings(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    _store(db, native_schema, kind="verification", revision="r" * 64, head=HEAD)
    db.execute(
        "INSERT INTO violation(id,rule,status,body_json) VALUES ('1','R','FAIL',?)",
        (json.dumps("x" * 100_000),),
    )
    sizes: list[int] = []

    def measure(_cursor: sqlite3.Cursor, row: tuple) -> tuple:
        sizes.append(len(json.dumps(row)))
        return row

    db.row_factory = measure
    assert frame_summary(db) == ("r" * 64, HEAD, None)
    assert sum(sizes) < 1000
    db.close()


def test_windows_skip_unrelated_findings_and_keep_cursor_order(
    tmp_path: Path, native_schema: str
) -> None:
    db = sqlite3.connect(":memory:")
    _store(db, native_schema, kind="verification")
    db.execute(
        "INSERT INTO violation(id,rule,status,body_json) VALUES ('1','R','FAIL',?)",
        (json.dumps("x" * 100_000),),
    )
    db.executemany(
        "INSERT INTO verification_window(rule,id,window_kind,body_json) VALUES ('W',?,'runtime',?)",
        [
            (name, json.dumps({"id": name, "component": {}, "cause": "runtime"}))
            for name in ("z", "a", "m")
        ],
    )
    sizes: list[int] = []

    def measure(_cursor: sqlite3.Cursor, row: tuple) -> tuple:
        sizes.append(len(json.dumps(row)))
        return row

    db.row_factory = measure
    first = read_windows(db, tmp_path, {"limit": 2}, {}, "snap", None)
    last = read_windows(db, tmp_path, {"cursor": first["next_cursor"]}, {}, "snap", None)
    assert [item["window"]["id"] for item in first["items"] + last["items"]] == ["a", "m", "z"]
    assert first["total"] == last["total"] == 3 and last["next_cursor"] is None
    assert sum(sizes) < 2000
    db.close()


def _part(part: str, digest: str, *, head: str = HEAD, dirty: bool = False) -> tuple:
    return part, head, int(dirty), digest


def _overview(
    tmp_path: Path,
    native_schema: str,
    *coverage: tuple,
    name: str = "identity",
    kind: str = "discovery",
    revision: str | None = None,
    digest: str | None = None,
) -> dict:
    path = tmp_path / f"{name}.sqlite"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind=kind, root=tmp_path, revision=revision, digest=digest)
        db.executemany(
            "INSERT INTO coverage_part(part,built_at_head,built_dirty,source_digest) "
            "VALUES (?,?,?,?)",
            coverage,
        )
    return query(path, tmp_path, "overview", {})["identity"]


def test_a_measured_snapshot_restates_the_identity_of_the_core(
    tmp_path: Path, native_schema: str
) -> None:
    assert _overview(
        tmp_path,
        native_schema,
        _part("core", "d1", dirty=True),
        _part("studio", "d2", dirty=True),
        digest="c1",
    ) == {
        "git_head": HEAD,
        "dirty": True,
        "parts": [
            {"part": "core", "git_head": HEAD, "dirty": True, "source_digest": "d1"},
            {"part": "studio", "git_head": HEAD, "dirty": True, "source_digest": "d2"},
        ],
        "contract_digest": "c1",
        "contract_revision": None,
    }


def test_parts_that_disagree_state_no_common_revision(tmp_path: Path, native_schema: str) -> None:
    identity = _overview(
        tmp_path,
        native_schema,
        _part("core", "d1"),
        _part("studio", "d2", head="b" * 40, dirty=True),
    )
    assert identity["git_head"] is None and identity["dirty"] is None
    assert [part["git_head"] for part in identity["parts"]] == [HEAD, "b" * 40]


def test_cached_overview_keeps_parts_separate_from_caller_edits(
    tmp_path: Path, native_schema: str
) -> None:
    expected = _overview(tmp_path, native_schema, _part("core", "d1"))
    cache = ProjectionCache()
    path = tmp_path / "identity.sqlite"
    first = query(path, tmp_path, "overview", {}, verification_cache=cache)
    first["identity"]["parts"][0]["source_digest"] = "changed"
    assert query(path, tmp_path, "overview", {}, verification_cache=cache)["identity"] == expected


def test_missing_coverage_invents_nothing(tmp_path: Path, native_schema: str) -> None:
    empty = {
        "git_head": None,
        "dirty": None,
        "parts": [],
        "contract_digest": None,
        "contract_revision": None,
    }
    assert _overview(tmp_path, native_schema) == empty
    assert _overview(tmp_path, native_schema, name="no-coverage", kind="verification") == empty


def test_a_target_states_only_its_contract_revision(tmp_path: Path, native_schema: str) -> None:
    path = tmp_path / "target.sqlite"
    layers = {"part": "app", "layers": ["delivery", "domain"]}
    rules = [{"id": "delivery-depends-on-domain"}]
    declarations = {"components": 2}
    contract = {"component": "app"}
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind="target", revision="rev-digest", root=tmp_path)
        db.execute(
            "INSERT INTO contract_revision(digest,files_json,rules_json,declarations_json) "
            "VALUES ('rev-digest','{}',?,?)",
            (json.dumps(rules), json.dumps(declarations)),
        )
        db.execute(
            "INSERT INTO declared_layers(seq,part,layers_json,body_json) VALUES (0,'app',?,?)",
            (json.dumps(layers["layers"]), json.dumps(layers)),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) VALUES ('system','App','system','',?)",
            (json.dumps({"contract_path": ".archkeel.json"}),),
        )
        db.execute(
            "INSERT INTO declared_document(path,component_id,body_json) "
            "VALUES ('.archkeel.json','app',?)",
            (json.dumps(contract),),
        )
    result = query(path, tmp_path, "overview", {})
    identity = result["identity"]
    assert identity["contract_revision"] == "rev-digest"
    assert identity["git_head"] is None and identity["parts"] == []
    assert result["layers"] == [layers]
    assert result["store_layers"] == {
        "present": ["base"],
        "code": "not_requested",
        "code_error": None,
    }
    assert result["declared_rules"] == rules
    assert result["declarations"] == declarations
    assert result["contract_path"] == ".archkeel.json"
    assert result["contract_document"] == contract


def test_a_verification_snapshot_restates_contract_revision(
    tmp_path: Path, native_schema: str
) -> None:
    identity = _overview(
        tmp_path,
        native_schema,
        _part("core", "d1"),
        name="verified-rev",
        kind="verification",
        revision="r" * 64,
        digest="c1",
    )
    assert identity["contract_revision"] == "r" * 64
    assert identity["contract_digest"] == "c1"


def test_windows_query_bounds_locations_and_scoped_coverage(
    tmp_path: Path, native_schema: str
) -> None:
    root = tmp_path
    snap = root / "windows.sqlite"
    windows = [
        {
            "id": f"WIN-{index:03d}",
            "cause": "dynamic_import",
            "action": "replace with static import to make the dependency a closed door",
            "component": {"kind": "assigned", "component_id": "core"},
            "evidence": [f"LOC-{index:05d}"],
            "file": f"src/mod_{index % 50}.py",
            "line": index + 1,
        }
        for index in range(80)
    ]
    with sqlite3.connect(snap) as db:
        _store(db, native_schema, kind="verification", root=root)
        db.executemany(
            "INSERT INTO source_file(file_id,path) VALUES (?,?)",
            [(i + 1, f"src/mod_{i}.py") for i in range(50)],
        )
        db.executemany(
            "INSERT INTO location VALUES (?,?,?,?,?,?)",
            [(i + 1, f"LOC-{i:05d}", i % 50 + 1, i + 1, None, None) for i in range(3000)],
        )
        for window in windows:
            db.execute(
                "INSERT INTO verification_window VALUES (?,?,?,?,?,?,?,?,?)",
                (
                    "WINDOWS-ACCEPTED",
                    window["id"],
                    "",
                    "assigned",
                    "core",
                    window["file"],
                    window["line"],
                    0,
                    json.dumps(window),
                ),
            )
        selected = [f"src/f_{i}.py" for i in range(1500)]
        gaps = [w["id"] for w in windows] + [f"GAP-{i}" for i in range(420)]
        db.execute(
            "INSERT INTO coverage_part(part,source_digest,selected_files_json,"
            "inputs_count,gap_ids_json) VALUES (?,?,?,?,?)",
            ("core", "b" * 64, json.dumps(selected), len(selected), json.dumps(gaps)),
        )
        for index in range(200):
            gap = {"id": f"GAP-{index}", "kind": "dynamic", "reason": "x" * 100}
            db.execute(
                "INSERT INTO collection_gap VALUES (?,?,?,?,?,?,?)",
                (index, gap["id"], None, gap["kind"], gap["reason"], "[]", json.dumps(gap)),
            )

    page1 = query(snap, root, "windows", {"limit": 80})
    encoded = json.dumps(page1).encode()
    assert len(encoded) <= ANSWER_BYTES, f"windows response exceeded budget: {len(encoded)} bytes"
    assert page1["items"]
    assert page1["total"] == 80
    assert page1["truncated"] is True and page1["next_cursor"] is not None

    expected_locs = {loc for item in page1["items"] for loc in item["window"]["evidence"]}
    assert set(page1["locations"]) == expected_locs
    assert len(page1["locations"]) < 80  # excludes the ~2920+ unrelated locations

    [cov] = page1["scoped_coverage"]
    assert "source_observations" not in cov and "selected_files" not in cov and "inputs" not in cov
    assert cov["selected_files_count"] == 1500
    assert cov["inputs_count"] == 1500
    assert cov["gap_count"] == 500
    expected_ids = [item["window"]["id"] for item in page1["items"]]
    assert cov["gap_ids"] == expected_ids
    assert page1["collection_gaps_total"] == 200
    assert page1["collection_gaps"] == []

    # Next cursor continues cleanly without overlap.
    page2 = query(snap, root, "windows", {"limit": 50, "cursor": page1["next_cursor"]})
    assert page2["total"] == page1["total"]
    assert len(json.dumps(page2).encode()) <= ANSWER_BYTES
    ids1 = {item["window"]["id"] for item in page1["items"]}
    ids2 = {item["window"]["id"] for item in page2["items"]}
    assert ids2 and ids1.isdisjoint(ids2)
    assert page2["scoped_coverage"][0]["gap_ids"] == [
        item["window"]["id"] for item in page2["items"]
    ]
