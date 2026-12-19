# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""PR 5 safety-net guards: slim-store rejection, conservative freshness, and six-reader proof."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any

import pytest
from test_rust_base_readers_parity import ROOT, _prepare_pair

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.ownership import component_catalog
from archkeel.explorer.records.rows import ArtifactKind
from archkeel.explorer.review.atlas import read_atlas
from archkeel.explorer.review.contract_basis import contract_basis
from archkeel.explorer.review.engineering import (
    EngineeringPages,
    EngineeringView,
    read_engineering_review,
)
from archkeel.explorer.review.relationships import relationship_review
from archkeel.explorer.review.sites import _collect_sites
from archkeel.explorer.review.slim import load_slim_contract_frame
from archkeel.explorer.snapshot.store import _SLIM_FORMAT, SnapshotIdentity, open_snapshot
from archkeel.explorer.verification.verdict import snapshot_freshness


@pytest.fixture(scope="module")
def archkeel_pair(core_binary: Path, tmp_path_factory: pytest.TempPathFactory) -> Any:
    """Build legacy Python baseline and live Rust Base store for ArchKeel once per module."""
    tmp_path = tmp_path_factory.mktemp("archkeel-guards-pair")
    project = ProjectRoot.of(ROOT, "src/archkeel/archkeel.toml")
    py_path, rs_path, stack = _prepare_pair(
        core_binary, tmp_path, project, observed=False, system=True
    )
    try:
        yield py_path, rs_path
    finally:
        stack.close()


def _make_slim_copy(
    src: Path, dst: Path, *, user_version: int | None = None, sql: str = ""
) -> Path:
    """Copy a slim store into a writable SQLite file and apply one corruption mutation."""
    dst.parent.mkdir(parents=True, exist_ok=True)
    with sqlite3.connect(src.resolve().as_uri() + "?mode=ro&immutable=1", uri=True) as reader:
        with sqlite3.connect(dst) as writer:
            reader.backup(writer)
            if user_version is not None:
                writer.execute(f"PRAGMA user_version = {user_version}")
            if sql:
                writer.execute(sql)
            writer.commit()
    return dst


def test_open_snapshot_refuses_invalid_slim_stores(
    archkeel_pair: tuple[Path, Path], tmp_path: Path
) -> None:
    """Counter-examples: `open_snapshot` rejects tampered slim stores and enforces read-only."""
    _, rs_path = archkeel_pair
    with open_snapshot(rs_path) as rs_db:
        with pytest.raises(sqlite3.OperationalError):
            rs_db.execute("CREATE TABLE should_fail(x INTEGER)")

    wrong_key = _make_slim_copy(rs_path, tmp_path / f"{'0' * 64}.sqlite3")
    with pytest.raises(ValueError, match="identity mismatch"):
        with open_snapshot(wrong_key):
            pass

    incomplete = _make_slim_copy(
        rs_path, tmp_path / "incomplete.sqlite3", sql="UPDATE snapshot_meta SET complete=0"
    )
    with pytest.raises(ValueError, match="incomplete"):
        with open_snapshot(incomplete):
            pass

    bad_layer = _make_slim_copy(
        rs_path, tmp_path / "bad_layer.sqlite3", sql="UPDATE snapshot_meta SET layer='code'"
    )
    with pytest.raises(ValueError, match="layer"):
        with open_snapshot(bad_layer):
            pass

    bad_meta_fmt = _make_slim_copy(
        rs_path,
        tmp_path / "bad_meta_fmt.sqlite3",
        sql=f"UPDATE snapshot_meta SET format_version={_SLIM_FORMAT - 1}",
    )
    with pytest.raises(ValueError, match="incomplete"):
        with open_snapshot(bad_meta_fmt):
            pass

    mismatched_pragma = _make_slim_copy(
        rs_path, tmp_path / "pragma_mismatch.sqlite3", user_version=_SLIM_FORMAT - 1
    )
    with pytest.raises(ValueError, match="unsupported Explorer snapshot format"):
        with open_snapshot(mismatched_pragma):
            pass


def test_snapshot_freshness_with_current_is_conservative(
    archkeel_pair: tuple[Path, Path],
) -> None:
    """Passing a non-None `current` identity returns `stale` (never false `fresh`)."""
    _, rs_path = archkeel_pair
    with open_snapshot(rs_path) as rs_db:
        unknown = snapshot_freshness(rs_db, ROOT, None)
        assert unknown["freshness"] == "unknown"
        stale = snapshot_freshness(
            rs_db, ROOT, SnapshotIdentity("different-rev", "different-contract", "different-src")
        )
        assert stale["freshness"] == "stale"


def test_six_json_body_readers_on_slim_base(archkeel_pair: tuple[Path, Path]) -> None:
    """Empirical `#2913` addendum proof for all 6 JSON-body readers on slim Base schema."""
    py_path, rs_path = archkeel_pair
    # 1. dispatch.py
    py_disp = query(py_path, ROOT, "search", {"text": "dispatch", "limit": 5})
    rs_disp = query(rs_path, ROOT, "search", {"text": "dispatch", "limit": 5})
    assert rs_disp["items"]
    assert [i["id"] for i in rs_disp["items"]] == [i["id"] for i in py_disp["items"]]
    with open_snapshot(py_path) as py_db, open_snapshot(rs_path) as rs_db:
        py_cov = json.loads(py_db.execute("SELECT coverage FROM analysis").fetchone()[0])
        # 2. atlas.py
        py_atlas = read_atlas(py_db, py_cov)
        rs_atlas = read_atlas(rs_db, py_cov)
        assert [c["id"] for c in rs_atlas.data["components"]] == [
            c["id"] for c in py_atlas.data["components"]
        ]
        assert len(rs_atlas.data["modules"]) == len(py_atlas.data["modules"])
        assert rs_atlas.data["currents"] == py_atlas.data["currents"]
        py_atlas_ans = query(py_path, ROOT, "atlas", {})
        rs_atlas_ans = query(rs_path, ROOT, "atlas", {})
        assert rs_atlas_ans["total_violations"] == py_atlas_ans["total_violations"]
        assert rs_atlas_ans["total_gaps"] == py_atlas_ans["total_gaps"]
        # 3. relationships.py
        py_rel = relationship_review(
            py_db,
            ROOT,
            {"limit": 5},
            py_path.stem,
            None,
            None,
            kind="verification",
            coverage=py_cov,
            pages=EngineeringPages(),
        )
        rs_rel = relationship_review(
            rs_db,
            ROOT,
            {"limit": 5},
            rs_path.stem,
            None,
            None,
            kind="verification",
            coverage=py_cov,
            pages=EngineeringPages(),
        )
        assert rs_rel["counts"]["underlying_sites"] == py_rel["counts"]["underlying_sites"]
        assert rs_rel.get("status") == py_rel.get("status")
        assert rs_rel.get("grants") == py_rel.get("grants")
        rs_b = [a.get("binding") for a in rs_rel["observed_accesses"]]
        py_b = [a.get("binding") for a in py_rel["observed_accesses"]]
        common = min(len(rs_b), len(py_b))
        assert common > 0 and rs_b[:common] == py_b[:common]
        # 4. engineering.py
        py_eng = read_engineering_review(
            py_db,
            ROOT,
            {"limit": 5},
            py_path.stem,
            None,
            None,
            view=EngineeringView.FINDINGS,
            kind=ArtifactKind.VERIFICATION,
            coverage=py_cov,
            pages=EngineeringPages(),
        )
        rs_eng = read_engineering_review(
            rs_db,
            ROOT,
            {"limit": 5},
            rs_path.stem,
            None,
            None,
            view=EngineeringView.FINDINGS,
            kind=ArtifactKind.VERIFICATION,
            coverage=py_cov,
            pages=EngineeringPages(),
        )
        assert rs_eng.get("total") == py_eng.get("total")
        assert [i.get("id") for i in rs_eng.get("items", [])] == [
            i.get("id") for i in py_eng.get("items", [])
        ]
        # 5. sites.py
        py_names, py_by_name, _ = component_catalog(py_db)
        rs_names, rs_by_name, _ = component_catalog(rs_db)
        py_sites = _collect_sites(py_db, py_names, py_by_name, "", "", "", None, False)
        rs_sites = _collect_sites(rs_db, rs_names, rs_by_name, "", "", "", None, False)
        assert len(rs_sites.accesses) == len(py_sites.accesses)
        py_ev = next(
            (e for a in py_sites.accesses for e in a.get("evidence", []) if "end_line" in e),
            None,
        )
        if py_ev is not None:
            rs_by_ref = {
                (e["path"], e["line"], e["reference"]): e
                for a in rs_sites.accesses
                for e in a.get("evidence", [])
            }
            matched = rs_by_ref.get((py_ev["path"], py_ev["line"], py_ev["reference"]))
            assert matched is not None
            assert matched.get("end_line") == py_ev.get("end_line")
            assert matched.get("column") == py_ev.get("column")
        # 6. contract_basis.py
        py_cb = contract_basis(
            py_db, ROOT, {"limit": 25}, py_path.stem, None, None, ArtifactKind.VERIFICATION
        )
        rs_cb = contract_basis(
            rs_db, ROOT, {"limit": 25}, rs_path.stem, None, None, ArtifactKind.VERIFICATION
        )
        assert rs_cb.get("total") == py_cb.get("total")
        # F1 proof: hold links carrying a gap must preserve gap_reason.
        py_frame = json.loads(py_db.execute("SELECT document FROM frame").fetchone()[0])
        rs_frame = load_slim_contract_frame(rs_db, all_links=True)
        py_gaps = {g["id"]: g for g in py_frame["verification"]["gaps"]}
        rs_gaps = {g["id"]: g for g in rs_frame["verification"]["gaps"]}
        assert any(gid in rs_gaps for gid in py_gaps)
        hold_gap_ids = [
            gid
            for holds in (rs_frame.get("rule_holds") or {}).values()
            for hold in holds
            for gid in (hold.get("gap_ids") or [])
        ]
        if hold_gap_ids:
            assert any(gid in rs_gaps for gid in hold_gap_ids), "hold gap_ids did not join gap.id"
            for gid in hold_gap_ids:
                if gid in py_gaps:
                    assert gid in rs_gaps
                    assert rs_gaps[gid]["reason"] == py_gaps[gid]["reason"]
                    # Rust finding_rows.rs stores `at` ("path:line") and `evidence_ids`,
                    # omitting `locations` (documented Q21 Rust follow-up).
                    if py_gaps[gid].get("locations"):
                        assert rs_gaps[gid].get("at") or rs_gaps[gid].get("locations")
