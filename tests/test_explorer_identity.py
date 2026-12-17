# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that the Explorer overview restates the identity that the core measured."""

import json
import sqlite3
from pathlib import Path

from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.rows import ContractRevision, frame_summary
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.results import read_windows

TOPOLOGY = {"version": 1, "components": [], "modules": [], "edges": []}
HEAD = "a" * 40


def test_verdict_reads_the_revision_without_transferring_the_findings() -> None:
    db = sqlite3.connect(":memory:")
    db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
    revision = {"contract_revision": "r" * 64, "git_head": HEAD}
    verification = {"revision": revision, "findings": ["x" * 100_000]}
    db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"verification": verification}),))
    sizes: list[int] = []

    def measure(_cursor: sqlite3.Cursor, row: tuple) -> tuple:
        sizes.append(len(json.dumps(row)))
        return row

    db.row_factory = measure
    assert frame_summary(db) == ("r" * 64, HEAD, None)
    assert sum(sizes) < 1000
    db.close()


def test_windows_skip_unrelated_frame_data_and_keep_cursor_order(tmp_path: Path) -> None:
    db = sqlite3.connect(":memory:")
    db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
    windows = [{"id": name, "component": {}, "cause": "runtime"} for name in ("z", "a", "m")]
    document = {"windows": {"W": windows}, "verification": {"findings": ["x" * 100_000]}}
    db.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))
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


def _part(part: str, digest: str, *, head: str = HEAD, dirty: bool = False) -> dict:
    return {
        "part": part,
        "snapshot": {"root": ".", "git_head": head, "dirty": dirty},
        "source_digest": digest,
    }


def _overview(tmp_path: Path, frame: dict | None, name: str = "identity") -> dict:
    def build(db: sqlite3.Connection) -> None:
        populate(db, TOPOLOGY, tmp_path)
        if frame is not None:
            db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
            db.execute("INSERT INTO frame VALUES (?)", (json.dumps(frame),))

    path = tmp_path / f"{name}.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "contract", "tree"), build, "UNKNOWN")
    return query(path, tmp_path, "overview", {})["identity"]


def test_a_measured_snapshot_restates_the_identity_of_the_core(tmp_path: Path) -> None:
    frame = {
        "coverage": [_part("core", "d1", dirty=True), _part("studio", "d2", dirty=True)],
        "contract_digest": "c1",
    }
    assert _overview(tmp_path, frame) == {
        "git_head": HEAD,
        "dirty": True,
        "parts": [
            {"part": "core", "git_head": HEAD, "dirty": True, "source_digest": "d1"},
            {"part": "studio", "git_head": HEAD, "dirty": True, "source_digest": "d2"},
        ],
        "contract_digest": "c1",
        "contract_revision": None,
    }


def test_parts_that_disagree_state_no_common_revision(tmp_path: Path) -> None:
    frame = {"coverage": [_part("core", "d1"), _part("studio", "d2", head="b" * 40, dirty=True)]}
    identity = _overview(tmp_path, frame)
    assert identity["git_head"] is None and identity["dirty"] is None
    assert [part["git_head"] for part in identity["parts"]] == [HEAD, "b" * 40]


def test_cached_overview_keeps_parts_separate_from_caller_edits(tmp_path: Path) -> None:
    expected = _overview(tmp_path, {"coverage": [_part("core", "d1")]})
    cache = ProjectionCache()
    path = tmp_path / "identity.sqlite"
    first = query(path, tmp_path, "overview", {}, verification_cache=cache)
    first["identity"]["parts"][0]["source_digest"] = "changed"
    assert query(path, tmp_path, "overview", {}, verification_cache=cache)["identity"] == expected


def test_a_missing_frame_or_coverage_invents_nothing(tmp_path: Path) -> None:
    empty = {
        "git_head": None,
        "dirty": None,
        "parts": [],
        "contract_digest": None,
        "contract_revision": None,
    }
    assert _overview(tmp_path, None) == empty
    assert _overview(tmp_path, {"coverage": None}, "no-coverage") == empty


def test_a_target_states_only_its_contract_revision(tmp_path: Path) -> None:
    def build(db: sqlite3.Connection) -> None:
        populate(db, TOPOLOGY, tmp_path, contract_revision=ContractRevision("rev-digest", {}))

    path = tmp_path / "target.sqlite"
    publish_snapshot(
        path, SnapshotIdentity("rev-digest", "policy", "target"), build, "not collected"
    )
    identity = query(path, tmp_path, "overview", {})["identity"]
    assert identity["contract_revision"] == "rev-digest"
    assert identity["git_head"] is None and identity["parts"] == []


def test_a_verification_snapshot_restates_contract_revision_from_frame(tmp_path: Path) -> None:
    frame = {
        "coverage": [_part("core", "d1")],
        "contract_digest": "c1",
        "verification": {"revision": {"contract_revision": "r" * 64}},
    }
    identity = _overview(tmp_path, frame, "verified-rev")
    assert identity["contract_revision"] == "r" * 64
    assert identity["contract_digest"] == "c1"
