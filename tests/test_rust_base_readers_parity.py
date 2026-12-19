# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""PR 5 safety-net verification: Rust Base store answers vs legacy Python Base baseline."""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
from contextlib import ExitStack
from pathlib import Path
from typing import Any

import pytest

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreFrame
from archkeel.exchange.core_json import as_object
from archkeel.exchange.scan import ScanOptions, explorer_scan
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.publish.prepare import _project_gaps, prepare_snapshot, prepare_target
from archkeel.explorer.publish.target import (
    enrich_topology_from_contract,
    publish_target,
    read_contract,
)
from archkeel.explorer.publish.verdict import _verdict_rows
from archkeel.explorer.query.dispatch import populate, query, system_map_edges
from archkeel.explorer.snapshot.core_explorer_identity import fingerprint
from archkeel.explorer.snapshot.store import (
    _SLIM_FORMAT,
    SnapshotIdentity,
    open_snapshot,
    publish_snapshot,
)

ROOT = Path(__file__).parents[1]
_HTTPX_COMMIT = "e347fb5e93b91f7cf63a575f595f33db8d90fe20"
Row = dict[str, Any]


def _build_legacy_py_base(
    core_binary: Path,
    py_db: Path,
    project: ProjectRoot,
    *,
    observed: bool,
    system: bool,
) -> Path:
    """Build a legacy Python Base store directly inside tests for answer comparison."""
    snapshot, digests = fingerprint(project, core_binary, discovery=observed, system=system)
    options = ScanOptions(
        config_given=not observed, system=system, discovery=observed, explorer=True, topology=True
    )
    _, frame_obj = explorer_scan(options, project, core_binary, code_index=False)
    if observed:
        document = dict(as_object(frame_obj, "discovery frame"))
        topology: Row = {
            "version": 1,
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": document["explorer"],
            "locations": document["locations"],
            "connectors": document.get("connectors", []),
            "coverage": document.get("coverage"),
            "collection_gaps": document.get("collection_gaps"),
            "gaps": _project_gaps(document.get("collection_gaps")),
            "observed_only": True,
            "code_index": False,
            "verdict": None,
        }

        def build_disc(conn: sqlite3.Connection) -> None:
            populate(conn, topology, project.path, file_digests=digests)
            conn.execute("CREATE TABLE frame(document TEXT NOT NULL)")
            conn.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))

        publish_snapshot(
            py_db,
            snapshot,
            build_disc,
            "UNKNOWN",
            system_edges=system_map_edges,
            config=project.config,
            discovery=True,
            system=system,
        )
        return py_db

    assert isinstance(frame_obj, CoreFrame) and frame_obj.topology is not None
    document = dict(frame_obj.document)
    topology = dict(as_object(document["topology"], "frame.topology"))
    topology["explorer"] = document.get("explorer", [])
    topology["locations"] = document.get("locations", {})
    topology["connectors"] = document.get("connectors", [])
    topology["file_sizes"] = document.get("file_sizes")
    topology["coverage"] = document.get("coverage")
    topology["contract_revision"] = document.get("contract_revision")
    if "system" in document:
        sys_info = as_object(document["system"], "frame.system")
        parts = sys_info["parts"]
        part_ids = {p["id"] for p in parts} if isinstance(parts, list) else set()
        topology["system_parts"] = parts
        topology["interfaces"] = [
            row
            for row in (sys_info.get("interfaces") or [])
            if isinstance(row, dict)
            and row.get("source") in part_ids
            and row.get("target") in part_ids
        ]
    enrich_topology_from_contract(topology, project.path, core_binary)
    collect = as_object(as_object(document["self_test"], "self_test")["collect"], "collect")
    contract_files = as_object(collect["contract_files"], "contract_files")
    assessed = (
        {m.path for m in frame_obj.topology.modules}
        | set(contract_files)
        | {Path(project.config).as_posix()}
    )
    rows = _verdict_rows(frame_obj, document, digests, assessed)

    def build_verif(conn: sqlite3.Connection) -> None:
        display = topology | {"verdict": frame_obj.status.value, "observed_only": False}
        populate(conn, display, project.path, rows, file_digests=digests)
        conn.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        conn.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))

    coverage = (
        "complete"
        if frame_obj.topology.complete and not frame_obj.topology.truncated
        else "UNKNOWN"
    )
    publish_snapshot(
        py_db,
        snapshot,
        build_verif,
        coverage,
        system_edges=system_map_edges,
        config=project.config,
        discovery=False,
        system=system,
    )
    return py_db


def _prepare_pair(
    core_binary: Path,
    tmp_path: Path,
    project: ProjectRoot,
    *,
    observed: bool,
    system: bool,
) -> tuple[Path, Path, ExitStack]:
    stack = ExitStack()
    py_path = _build_legacy_py_base(
        core_binary, tmp_path / "legacy.sqlite3", project, observed=observed, system=system
    )
    old_cache = os.environ.get("XDG_CACHE_HOME")
    try:
        os.environ["XDG_CACHE_HOME"] = str(tmp_path / "rs-cache")
        rs_path, _ = prepare_snapshot(
            project,
            core_binary,
            lambda _t: (_ for _ in ()).throw(
                AssertionError("Rust Base must not invoke Python scan")
            ),
            observed=observed,
            system=system,
            lease=stack,
        )
    finally:
        if old_cache is None:
            os.environ.pop("XDG_CACHE_HOME", None)
        else:
            os.environ["XDG_CACHE_HOME"] = old_cache
    return py_path, rs_path, stack


@pytest.fixture(scope="module")
def archkeel_pair(core_binary: Path, tmp_path_factory: pytest.TempPathFactory) -> Any:
    """Build legacy Python baseline and live Rust Base store for ArchKeel once per module."""
    tmp_path = tmp_path_factory.mktemp("archkeel-pair")
    project = ProjectRoot.of(ROOT, "src/archkeel/archkeel.toml")
    py_path, rs_path, stack = _prepare_pair(
        core_binary, tmp_path, project, observed=False, system=True
    )
    try:
        yield py_path, rs_path
    finally:
        stack.close()


def test_direct_cutover_format_matches_generated_schema() -> None:
    """Store format constant stays aligned with generated `exchange/store_schema.py`."""
    assert _SLIM_FORMAT == CURRENT_STORE_FORMAT


def test_archkeel_verification_base_answers_and_store_layers(
    archkeel_pair: tuple[Path, Path],
) -> None:
    """Compare all Base answers on ArchKeel between legacy Python baseline and Rust Base store."""
    py_path, rs_path = archkeel_pair
    assert py_path != rs_path
    with open_snapshot(rs_path) as rs_db:
        tables = {r[0] for r in rs_db.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
        assert "snapshot_meta" in tables
        assert "frame" not in tables

    cases: list[tuple[str, Row]] = [
        ("overview", {"limit": 5}),
        ("map", {"view": "components", "limit": 10}),
        ("map", {"view": "hierarchy", "limit": 10}),
        ("map", {"view": "modules", "limit": 10}),
        ("search", {"text": "dispatch", "limit": 5}),
        ("verdict", {}),
        ("rules", {"limit": 10}),
        ("findings", {"limit": 5}),
        ("findings", {"group_by": "pair_cause", "limit": 5}),
        ("unknowns", {"limit": 5}),
        ("verification", {"limit": 5}),
        ("limitations", {"limit": 10}),
        ("atlas", {}),
        ("engineering_review", {"view": "findings", "limit": 5}),
        ("engineering_review", {"view": "coupling", "limit": 5}),
        ("engineering_review", {"view": "surface", "limit": 5}),
        ("engineering_review", {"view": "dependencies", "limit": 5}),
        ("engineering_review", {"view": "contract", "limit": 5}),
        ("relationship_review", {"limit": 5}),
        ("windows", {"limit": 5}),
    ]
    for op, args in cases:
        py_ans = query(py_path, ROOT, op, args)
        rs_ans = query(rs_path, ROOT, op, args)
        assert rs_ans.get("store_layers") == {
            "present": ["base"],
            "code": "not_requested",
            "code_error": None,
        }, f"missing/invalid store_layers for {op} {args}"
        assert "store_layers" not in py_ans
        if op == "overview":
            assert rs_ans["artifact"]["kind"] == py_ans["artifact"]["kind"]
            assert [i["id"] for i in rs_ans["items"]] == [i["id"] for i in py_ans["items"]]
        elif op == "map":
            assert [i["id"] for i in rs_ans["items"]] == [i["id"] for i in py_ans["items"]]
            assert len(rs_ans["edges"]) == len(py_ans["edges"])
        elif op == "search":
            assert [i["id"] for i in rs_ans["items"]] == [i["id"] for i in py_ans["items"]]
        elif op == "verdict":
            for key in ("status", "exit_code", "rules_violated", "unknown", "violations", "gaps"):
                assert rs_ans.get(key) == py_ans.get(key), f"verdict {key} mismatch"
        elif op == "rules":
            assert rs_ans["total"] == py_ans["total"]
            assert [i["rule"] for i in rs_ans["items"]] == [i["rule"] for i in py_ans["items"]]
            assert [i["status"] for i in rs_ans["items"]] == [i["status"] for i in py_ans["items"]]
        elif op in ("findings", "unknowns", "windows"):
            assert rs_ans["total"] == py_ans["total"]
            assert len(rs_ans["items"]) == len(py_ans["items"])
        elif op == "verification":
            for key in ("status", "counts", "findings_count", "gaps_count"):
                assert rs_ans["verification"][key] == py_ans["verification"][key]
        elif op == "limitations":
            for key in ("recorded", "total", "absence_proven"):
                assert rs_ans[key] == py_ans[key]
        elif op == "atlas":
            assert len(rs_ans["components"]) == len(py_ans["components"])
            assert len(rs_ans["modules"]) == len(py_ans["modules"])
            assert rs_ans["total_violations"] == py_ans["total_violations"]
            assert rs_ans["total_gaps"] == py_ans["total_gaps"]
        elif op == "engineering_review":
            assert rs_ans.get("total") == py_ans.get("total"), f"eng {args} total mismatch"
            assert len(rs_ans.get("items", [])) == len(py_ans.get("items", []))
        elif op == "relationship_review":
            assert rs_ans["counts"]["underlying_sites"] == py_ans["counts"]["underlying_sites"]
            # Slim relation_evidence omits EVD-* strings (Q21 follow-up), so ANSWER_BYTES fits
            # more sites; leading observed bindings must still match in order.
            rs_b = [a.get("binding") for a in rs_ans["observed_accesses"]]
            py_b = [a.get("binding") for a in py_ans["observed_accesses"]]
            common = min(len(rs_b), len(py_b))
            assert common > 0
            assert rs_b[:common] == py_b[:common]

    first_id = query(py_path, ROOT, "overview", {"limit": 1})["items"][0]["id"]
    py_rel = query(py_path, ROOT, "relations", {"element": first_id, "limit": 5})
    rs_rel = query(rs_path, ROOT, "relations", {"element": first_id, "limit": 5})
    assert rs_rel["store_layers"]["present"] == ["base"]
    assert [r["id"] for r in rs_rel["items"]] == [r["id"] for r in py_rel["items"]]


def test_target_store_layers_do_not_collide_with_declared_layers(
    core_binary: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Target `overview` preserves `result['layers']` alongside `result['store_layers']` (Q20)."""
    stack = ExitStack()
    try:
        contract = read_contract(ROOT, core_binary)
        py_path = tmp_path / "py_target.sqlite3"
        publish_target(
            py_path, ROOT, SnapshotIdentity(contract.revision.digest, "p", "t"), contract
        )

        monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "rs-cache"))
        rs_path, _ = prepare_target(ROOT, stack, core_binary)

        py_ov = query(py_path, ROOT, "overview", {"limit": 5})
        rs_ov = query(rs_path, ROOT, "overview", {"limit": 5})
        assert rs_ov["layers"] == py_ov["layers"]
        assert rs_ov["store_layers"] == {
            "present": ["base"],
            "code": "not_requested",
            "code_error": None,
        }
        py_map = query(py_path, ROOT, "map", {"view": "components", "limit": 10})
        rs_map = query(rs_path, ROOT, "map", {"view": "components", "limit": 10})
        assert [i["id"] for i in rs_map["items"]] == [i["id"] for i in py_map["items"]]
        assert rs_map.get("declared_uml") == py_map.get("declared_uml")
    finally:
        stack.close()


def test_discovery_base_answers_fixture(core_binary: Path, tmp_path: Path) -> None:
    """Discovery Base answers match between legacy Python baseline and Rust Base store."""
    repo = tmp_path / "sample-py"
    (repo / "pkg").mkdir(parents=True)
    (repo / "pyproject.toml").write_text(
        '[project]\nname = "sample-py"\nversion = "0.1.0"\n', encoding="utf-8"
    )
    (repo / "pkg" / "__init__.py").write_text("", encoding="utf-8")
    (repo / "pkg" / "a.py").write_text("def greet() -> str:\n    return 'hi'\n", encoding="utf-8")
    (repo / "pkg" / "b.py").write_text(
        "from pkg.a import greet\n\ndef run() -> str:\n    return greet()\n", encoding="utf-8"
    )
    subprocess.run(["git", "init", "-q", str(repo)], check=True)
    subprocess.run(["git", "-C", str(repo), "config", "user.email", "t@example.com"], check=True)
    subprocess.run(["git", "-C", str(repo), "config", "user.name", "T"], check=True)
    subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
    subprocess.run(["git", "-C", str(repo), "commit", "-q", "-m", "init"], check=True)

    project = ProjectRoot.of(repo, None)
    py_path, rs_path, stack = _prepare_pair(
        core_binary, tmp_path, project, observed=True, system=False
    )
    try:
        for op, args in (
            ("overview", {"limit": 10}),
            ("map", {"view": "components", "limit": 10}),
            ("search", {"text": "greet", "limit": 10}),
            ("atlas", {}),
            ("limitations", {"limit": 10}),
        ):
            py_ans = query(py_path, repo, op, args)
            rs_ans = query(rs_path, repo, op, args)
            assert rs_ans["store_layers"]["present"] == ["base"]
            if op == "search":
                # Both pages obey ANSWER_BYTES; slim drops duplicate keys so more items can fit.
                rs_ids = [i["id"] for i in rs_ans["items"]]
                py_ids = [i["id"] for i in py_ans["items"]]
                common = min(len(rs_ids), len(py_ids))
                assert common > 0
                assert rs_ids[:common] == py_ids[:common]
            elif op in ("overview", "map"):
                assert [i["id"] for i in rs_ans["items"]] == [i["id"] for i in py_ans["items"]]
            elif op == "atlas":
                assert len(rs_ans["modules"]) == len(py_ans["modules"])
            elif op == "limitations":
                assert rs_ans["recorded"] == py_ans["recorded"]
                assert rs_ans["total"] == py_ans["total"]
    finally:
        stack.close()


def test_httpx_discovery_base_answers_if_available(core_binary: Path, tmp_path: Path) -> None:
    """Discovery Base answers on `encode/httpx` when `ARCHKEEL_HTTPX_SOURCE` is set."""
    raw_src = os.environ.get("ARCHKEEL_HTTPX_SOURCE", "").strip()
    if not raw_src:
        pytest.skip("ARCHKEEL_HTTPX_SOURCE not set")
    httpx_root = Path(raw_src).resolve()
    head = subprocess.run(
        ["git", "-C", str(httpx_root), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    assert head == _HTTPX_COMMIT
    project = ProjectRoot.of(httpx_root, "archkeel.toml")
    py_path, rs_path, stack = _prepare_pair(
        core_binary, tmp_path, project, observed=True, system=False
    )
    try:
        for op, args in (
            ("overview", {"limit": 10}),
            ("map", {"view": "components", "limit": 10}),
            ("search", {"text": "Client", "limit": 10}),
            ("atlas", {}),
            ("limitations", {"limit": 10}),
        ):
            py_ans = query(py_path, httpx_root, op, args)
            rs_ans = query(rs_path, httpx_root, op, args)
            assert rs_ans["store_layers"]["present"] == ["base"]
            if op == "search":
                # Both pages obey ANSWER_BYTES; slim drops duplicate keys so more items can fit.
                rs_ids = [i["id"] for i in rs_ans["items"]]
                py_ids = [i["id"] for i in py_ans["items"]]
                common = min(len(rs_ids), len(py_ids))
                assert common > 0
                assert rs_ids[:common] == py_ids[:common]
            elif op in ("overview", "map"):
                assert [i["id"] for i in rs_ans["items"]] == [i["id"] for i in py_ans["items"]]
            elif op == "atlas":
                assert len(rs_ans["modules"]) == len(py_ans["modules"])
            elif op == "limitations":
                assert rs_ans["total"] == py_ans["total"]
        py_mh = query(
            py_path,
            httpx_root,
            "map",
            {"hide_tests": True, "limit": 50, "parent": "system", "view": "hierarchy"},
        )
        rs_mh = query(
            rs_path,
            httpx_root,
            "map",
            {"hide_tests": True, "limit": 50, "parent": "system", "view": "hierarchy"},
        )
        assert rs_mh["edge_total"] == py_mh["edge_total"]
        assert rs_mh["items"][0].get("source") == py_mh["items"][0].get("source")
        assert rs_mh["items"][0].get("source") is not None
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
    from archkeel.explorer.verification.verdict import snapshot_freshness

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
        # F1 proof: hold links carrying a gap must preserve gap_reason and locations.
        from archkeel.explorer.review.slim import load_slim_contract_frame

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
