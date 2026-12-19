# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Temporary PR 3 parity tests: Rust Base store writer vs Python populate() (deleted in PR 7)."""

from __future__ import annotations

import json
import sqlite3
import subprocess
from pathlib import Path
from typing import Any

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreFrame
from archkeel.exchange.core_json import as_object
from archkeel.exchange.scan import ScanOptions, explorer_scan
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT, STRIPPED_BODY_FIELDS
from archkeel.explorer.publish.prepare import _project_gaps
from archkeel.explorer.publish.target import (
    enrich_topology_from_contract,
    publish_target,
    read_contract,
)
from archkeel.explorer.publish.verdict import _verdict_rows
from archkeel.explorer.query.dispatch import populate, system_map_edges
from archkeel.explorer.snapshot.core_explorer_identity import fingerprint
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

ROOT = Path(__file__).parents[1]
_MAX_ARCHKEEL_BASE_BYTES = 145 * 1024 * 1024
_HTTPX_COMMIT = "e347fb5e93b91f7cf63a575f595f33db8d90fe20"
Row = dict[str, Any]


def _run_rust_base_store(binary: Path, cache_dir: Path, payload: Row) -> tuple[Row, Path]:
    proc = subprocess.run(
        [str(binary), "scan", "--store", str(cache_dir)],
        input=json.dumps(payload).encode(),
        capture_output=True,
        check=False,
    )
    assert proc.returncode == 0, f"scan --store failed ({proc.returncode}): {proc.stderr.decode()}"
    receipt = json.loads(proc.stdout.decode())
    store_path = Path(receipt["store_path"])
    assert store_path.is_file()
    return receipt, store_path


def _publish_legacy(
    path: Path,
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    frame_obj: CoreFrame | dict[str, object],
    *,
    observed: bool,
    code_index: bool,
    system: bool,
) -> None:
    """Build a legacy Python SQLite store inside temporary parity tests."""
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
            "code_index": code_index,
            "verdict": None,
        }

        def build_disc(conn: sqlite3.Connection) -> None:
            populate(conn, topology, project.path, file_digests=digests)
            if not code_index:
                conn.execute("CREATE TABLE frame(document TEXT NOT NULL)")
                conn.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))

        publish_snapshot(
            path,
            snapshot,
            build_disc,
            "UNKNOWN",
            system_edges=None if code_index else system_map_edges,
            config=project.config,
            discovery=True,
            system=system,
        )
        return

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
    enrich_topology_from_contract(topology, project.path, binary)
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
        path,
        snapshot,
        build_verif,
        coverage,
        system_edges=system_map_edges,
        config=project.config,
        discovery=False,
        system=system,
    )


def _run_py_verification(
    binary: Path, tmp_path: Path, project: ProjectRoot, *, system: bool
) -> Path:
    snapshot, digests = fingerprint(project, binary, discovery=False, system=system)
    options = ScanOptions(config_given=True, system=system, explorer=True, topology=True)
    _, frame_obj = explorer_scan(options, project, binary, code_index=False)
    assert isinstance(frame_obj, CoreFrame)
    py_db = tmp_path / "py_verif.sqlite3"
    _publish_legacy(
        py_db,
        project,
        binary,
        snapshot,
        digests,
        frame_obj,
        observed=False,
        code_index=False,
        system=system,
    )
    return py_db


def _materialize_system_map(db_path: Path) -> None:
    conn = sqlite3.connect(db_path)
    try:
        with conn:
            edges = list(system_map_edges(conn))
            conn.execute("CREATE TABLE system_map_edge(body TEXT NOT NULL)")
            conn.executemany("INSERT INTO system_map_edge VALUES (?)", [(e,) for e in edges])
    finally:
        conn.close()


def _run_py_discovery(binary: Path, tmp_path: Path, project: ProjectRoot) -> Path:
    py_db = tmp_path / "py_discovery.sqlite3"
    _, digests = fingerprint(project, binary, discovery=True, system=False)
    options = ScanOptions(config_given=False, discovery=True, explorer=True, topology=True)
    _, frame_obj = explorer_scan(options, project, binary, code_index=False)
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
    conn = sqlite3.connect(py_db)
    try:
        with conn:
            populate(conn, topology, project.path, file_digests=digests)
    finally:
        conn.close()
    _materialize_system_map(py_db)
    return py_db


def _run_py_target(binary: Path, tmp_path: Path, root: Path) -> Path:
    contract = read_contract(root, binary)
    py_db = tmp_path / "py_target.sqlite3"
    identity = SnapshotIdentity(contract.revision.digest, "target-policy", "target")
    publish_target(py_db, root, identity, contract)
    _materialize_system_map(py_db)
    return py_db


def _assert_slim_invariants(conn: sqlite3.Connection, artifact_kind: str) -> None:
    tables = {
        r[0] for r in conn.execute("SELECT name FROM sqlite_schema WHERE type='table'").fetchall()
    }
    assert "frame" not in tables
    assert conn.execute("PRAGMA user_version").fetchone()[0] == CURRENT_STORE_FORMAT
    assert conn.execute("SELECT layer, artifact_kind, complete FROM snapshot_meta").fetchone() == (
        "base",
        artifact_kind,
        1,
    )
    stripped = set(STRIPPED_BODY_FIELDS)
    for tbl in ("element", "relation"):
        for (raw,) in conn.execute(f"SELECT body FROM {tbl}"):
            leaked = set(json.loads(raw)) & stripped
            assert not leaked, f"{tbl}.body leaked stripped fields: {leaked}"


def _location_map(rs: sqlite3.Connection) -> dict[int, Row]:
    rows = rs.execute(
        "SELECT l.loc_id, l.ref_id, sf.path, l.line, sf.digest "
        "FROM location l JOIN source_file sf ON sf.file_id = l.file_id"
    ).fetchall()
    return {
        loc_id: {"ref_id": ref_id, "path": path, "line": line, "digest": digest}
        for loc_id, ref_id, path, line, digest in rows
    }


def _assert_locations_parity(py: sqlite3.Connection, rs: sqlite3.Connection) -> None:
    py_locs = {
        ref_id: (path, line, digest)
        for ref_id, path, line, digest in py.execute("SELECT id, path, line, digest FROM location")
    }
    rs_locs = {v["ref_id"]: (v["path"], v["line"], v["digest"]) for v in _location_map(rs).values()}
    assert rs_locs == py_locs


def _assert_elements_parity(py: sqlite3.Connection, rs: sqlite3.Connection) -> None:
    locs = _location_map(rs)
    py_els = {
        eid: (name, kind, parent, json.loads(body))
        for eid, name, kind, parent, body in py.execute(
            "SELECT id, name, kind, parent, body FROM element"
        )
    }
    rs_els: dict[str, tuple[Any, ...]] = {}
    for row in rs.execute(
        "SELECT id, name, kind, parent, part, language, path, fact_id, "
        "source_loc_id, body_end_line, is_test, layer, ownership, body FROM element"
    ):
        (
            eid,
            name,
            kind,
            parent,
            part,
            lang,
            path,
            fid,
            loc_id,
            end_line,
            is_test,
            layer,
            ownership,
            raw_body,
        ) = row
        raw_obj = json.loads(raw_body)
        rs_els[eid] = (
            name,
            kind,
            parent,
            part,
            lang,
            path,
            fid,
            loc_id,
            end_line,
            is_test,
            layer,
            ownership,
            raw_obj,
        )

    assert set(rs_els) == set(py_els)
    stripped = set(STRIPPED_BODY_FIELDS) | {"name", "parent", "qualified_name", "evidence_ids"}
    for eid, (pname, pkind, pparent, pbody) in py_els.items():
        (
            rname,
            rkind,
            rparent,
            rpart,
            rlang,
            rpath,
            rfid,
            loc_id,
            rend_line,
            ris_test,
            rlayer,
            rownership,
            raw_obj,
        ) = rs_els[eid]
        assert (rname, rkind, rparent) == (pname, pkind, pparent)
        assert (rpart, rlang, rpath, rfid, rend_line, bool(ris_test), rlayer, rownership) == (
            pbody.get("part"),
            pbody.get("language"),
            pbody.get("path"),
            pbody.get("fact_id"),
            pbody.get("body_end_line"),
            bool(pbody.get("is_test", False)),
            pbody.get("layer"),
            pbody.get("ownership"),
        )
        if pbody.get("source") is not None:
            assert loc_id is not None and locs[loc_id]["ref_id"] == pbody["source"]
        if "qualified_name" in pbody:
            assert rname == pbody["qualified_name"]
        nullable_cols = (
            "part",
            "language",
            "path",
            "fact_id",
            "body_end_line",
            "layer",
            "ownership",
        )
        single_decl = isinstance(de := pbody.get("declaration_evidence"), list) and len(de) <= 1
        p_norm = {
            k: v
            for k, v in pbody.items()
            if k not in stripped
            and not (k == "declaration_evidence" and single_decl)
            and v is not None
        }
        for nullable_col in nullable_cols:
            if nullable_col in pbody and pbody[nullable_col] is None:
                assert raw_obj.get(nullable_col) is None
        assert raw_obj == p_norm, f"element mismatch on {eid}"


def _assert_relations_parity(py: sqlite3.Connection, rs: sqlite3.Connection) -> None:
    locs = _location_map(rs)
    rs_ev: dict[str, list[Row]] = {}
    for rel_id, loc_id, role, part in rs.execute(
        "SELECT relation_id, loc_id, role, part FROM relation_evidence ORDER BY relation_id, seq"
    ):
        site: Row = {
            "path": locs[loc_id]["path"],
            "line": locs[loc_id]["line"],
            "reference": locs[loc_id]["ref_id"],
        }
        if role is not None:
            site["role"] = role
        if part is not None:
            site["part"] = part
        rs_ev.setdefault(rel_id, []).append(site)

    py_rels = {
        rid: (src, tgt, kind, json.loads(body))
        for rid, src, tgt, kind, body in py.execute(
            "SELECT id, source, target, kind, body FROM relation"
        )
    }
    rs_rels = {}
    for row in rs.execute(
        "SELECT id, source, target, kind, part, resolution, fact_id, edge_id, loc_id, "
        "count, evidence_count, origin_incomplete, source_name, target_name, body FROM relation"
    ):
        (
            rid,
            src,
            tgt,
            kind,
            part,
            res,
            fid,
            eid,
            _loc,
            cnt,
            ev_cnt,
            incomp,
            sname,
            tname,
            raw_body,
        ) = row
        ev = rs_ev.get(rid, [])
        assert len(ev) == ev_cnt
        rs_rels[rid] = (
            src,
            tgt,
            kind,
            part,
            res,
            fid,
            eid,
            cnt,
            bool(incomp),
            sname,
            tname,
            ev,
            json.loads(raw_body),
        )

    assert set(rs_rels) == set(py_rels)
    for rid, (psrc, ptgt, pkind, pbody) in py_rels.items():
        (rsrc, rtgt, rkind, rpart, rres, rfid, reid, rcnt, rincomp, rsname, rtname, rev, rbody) = (
            rs_rels[rid]
        )
        assert (rsrc or None, rtgt, rkind) == (psrc, ptgt, pkind), f"endpoint mismatch on {rid}"
        assert rpart == pbody.get("part")
        assert rres == pbody.get("resolution", "declared")
        assert rfid == pbody.get("fact_id")
        assert reid == pbody.get("edge_id")
        assert rcnt == pbody.get("count", 1)
        assert rincomp == bool(pbody.get("origin_evidence_incomplete", False))
        assert rsname == pbody.get("source_name")
        assert rtname == pbody.get("target_name")
        p_ev = [
            {k: v for k, v in item.items() if k in ("path", "line", "reference", "role", "part")}
            for item in pbody.get("evidence", [])
        ]
        assert rev == p_ev, f"evidence mismatch on {rid}"
        stripped_keys = {
            *STRIPPED_BODY_FIELDS,
            "source_name",
            "target_name",
            "source_display_name",
            "target_display_name",
            "source_owner",
            "target_owner",
            "evidence",
            "evidence_ids",
            "source_file",
            "source_definition_id",
            "target_definition_id",
            "candidates",
        }
        p_extra = {k: v for k, v in pbody.items() if k not in stripped_keys and v is not None}
        assert rbody == p_extra, f"relation body mismatch on {rid}"


def _assert_system_map_parity(py: sqlite3.Connection, rs: sqlite3.Connection) -> None:
    py_edges = [
        json.loads(raw) for (raw,) in py.execute("SELECT body FROM system_map_edge ORDER BY rowid")
    ]
    rs_edges = [
        {
            "source": src,
            "target": tgt,
            "kind": kind,
            "resolution": res,
            "count": cnt,
            "aggregate": bool(agg),
            "relation_id": rid,
            "aggregate_id": aid,
            "origin": origin,
            "source_name": sname,
            "target_name": tname,
        }
        for src, tgt, kind, res, cnt, agg, rid, aid, origin, sname, tname in rs.execute(
            "SELECT source, target, kind, resolution, count, aggregate, relation_id, "
            "aggregate_id, origin, source_name, target_name FROM system_map_edge ORDER BY seq"
        )
    ]
    norm_py = [
        {
            "source": e["source"],
            "target": e["target"],
            "kind": e["kind"],
            "resolution": e["resolution"],
            "count": e.get("count", 1),
            "aggregate": bool(e.get("aggregate", False)),
            "relation_id": e.get("relation_id") or e["id"],
            "aggregate_id": e.get("aggregate_id", ""),
            "origin": e.get("origin"),
            "source_name": e.get("source_name"),
            "target_name": e.get("target_name"),
        }
        for e in py_edges
    ]
    assert rs_edges == norm_py


def _jrows(conn: sqlite3.Connection, sql: str) -> list[tuple[Any, ...]]:
    return [(*r[:-1], json.loads(r[-1])) for r in conn.execute(sql)]


def _assert_verification_parity(py: sqlite3.Connection, rs: sqlite3.Connection) -> None:
    pv = py.execute("SELECT status, exit_code, rules_violated, unknown FROM verdict").fetchone()
    rv = rs.execute(
        "SELECT status, exit_code, rules_violated, unknown_rules FROM verification_summary"
    ).fetchone()
    assert rv == pv
    assert (
        rs.execute("SELECT rule, text FROM rationale ORDER BY rule").fetchall()
        == py.execute("SELECT rule, text FROM rationale ORDER BY rule").fetchall()
    )
    assert _jrows(rs, "SELECT id, body_json FROM rule_verdict ORDER BY id") == _jrows(
        py, "SELECT id, body FROM rule_verdict ORDER BY id"
    )
    assert _jrows(rs, "SELECT id, rule, body_json FROM violation ORDER BY id") == _jrows(
        py, "SELECT id, rule, body FROM violation ORDER BY id"
    )
    assert _jrows(rs, "SELECT id, kind, body_json FROM gap ORDER BY id") == _jrows(
        py, "SELECT id, kind, body FROM gap ORDER BY id"
    )
    ac_cols = "id, source_component, target_component"
    assert _jrows(
        rs, f"SELECT {ac_cols}, evidence_json FROM access_conformance ORDER BY id"
    ) == _jrows(py, f"SELECT {ac_cols}, body FROM access_conformance ORDER BY id")
    assert (
        rs.execute("SELECT path, digest FROM source ORDER BY path").fetchall()
        == py.execute("SELECT path, digest FROM source ORDER BY path").fetchall()
    )
    assert (
        rs.execute("SELECT path FROM excluded ORDER BY path").fetchall()
        == py.execute("SELECT path FROM excluded ORDER BY path").fetchall()
    )
