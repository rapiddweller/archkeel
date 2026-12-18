# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Temporary PR 4 parity tests: Rust Base+Code store vs Python code_index=True (deleted in PR 7)."""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
from pathlib import Path
from typing import Any

import pytest
from rust_base_store_parity_helpers import _run_rust_base_store

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import as_object
from archkeel.exchange.scan import ScanOptions, explorer_scan
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT, STRIPPED_BODY_FIELDS
from archkeel.explorer.publish.prepare import _publish
from archkeel.explorer.snapshot.core_explorer_identity import fingerprint

ROOT = Path(__file__).parents[1]
_MAX_ARCHKEEL_CODE_BYTES = 65 * 1024 * 1024
_HTTPX_COMMIT = "e347fb5e93b91f7cf63a575f595f33db8d90fe20"
Row = dict[str, Any]


def _run_py_code_index(binary: Path, tmp_path: Path, project: ProjectRoot, *, system: bool) -> Path:
    snapshot, digests = fingerprint(project, binary, discovery=True, system=system)
    options = ScanOptions(
        config_given=system,
        discovery=True,
        system=system,
        explorer=True,
        topology=True,
    )
    raw_bytes, frame_obj = explorer_scan(options, project, binary, code_index=True)
    document = dict(as_object(frame_obj, "discovery frame"))
    py_db = tmp_path / ("py_code_sys.sqlite3" if system else "py_code_disc.sqlite3")
    _publish(
        py_db,
        project,
        binary,
        snapshot,
        digests,
        lambda _proj: (raw_bytes, document),
        observed=True,
        code_index=True,
        system=system,
    )
    return py_db


def _open_rust_union(base_db: Path, code_db: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(base_db)
    conn.execute("ATTACH DATABASE ? AS code", (str(code_db),))
    return conn


def _assert_code_invariants(conn: sqlite3.Connection, artifact_kind: str) -> None:
    fk_errors = conn.execute("PRAGMA code.foreign_key_check").fetchall()
    assert not fk_errors, f"code FK check failed: {fk_errors}"
    assert conn.execute("PRAGMA code.user_version").fetchone()[0] == CURRENT_STORE_FORMAT
    meta_row = conn.execute(
        "SELECT layer, artifact_kind, complete FROM code.snapshot_meta"
    ).fetchone()
    assert meta_row == (
        "code",
        artifact_kind,
        1,
    )
    stripped = set(STRIPPED_BODY_FIELDS)
    for tbl in ("code.code_element", "code.code_relation"):
        for (raw,) in conn.execute(f"SELECT body FROM {tbl}"):
            leaked = set(json.loads(raw)) & stripped
            assert not leaked, f"{tbl}.body leaked stripped fields: {leaked}"
    base_locs = {r[0] for r in conn.execute("SELECT loc_id FROM main.location")}
    code_locs = {r[0] for r in conn.execute("SELECT loc_id FROM code.location")}
    assert not (base_locs & code_locs), "location.loc_id overlaps between main and code"
    base_files = {r[0] for r in conn.execute("SELECT file_id FROM main.source_file")}
    code_files = {r[0] for r in conn.execute("SELECT file_id FROM code.source_file")}
    assert not (base_files & code_files), "source_file.file_id overlaps between main and code"


def _assert_code_tables_parity(
    py_conn: sqlite3.Connection,
    rs_conn: sqlite3.Connection,
    *,
    full_element_parity: bool,
    allow_verification_base_diffs: bool = False,
) -> None:
    # 1. Elements (`main.element UNION ALL code.code_element`).
    py_els = {
        eid: (name, kind, parent)
        for eid, name, kind, parent in py_conn.execute("SELECT id, name, kind, parent FROM element")
    }
    rs_els = {
        eid: (name, kind, parent)
        for eid, name, kind, parent in rs_conn.execute(
            "SELECT id, name, kind, parent FROM main.element "
            "UNION ALL "
            "SELECT id, name, kind, parent FROM code.code_element"
        )
    }
    if full_element_parity:
        assert rs_els == py_els
    else:
        py_defs = {k: v for k, v in py_els.items() if k.startswith("definition")}
        rs_defs = {k: v for k, v in rs_els.items() if k.startswith("definition")}
        assert rs_defs == py_defs
        py_mods = {k for k in py_els if k.startswith("module")}
        rs_mods = {k for k in rs_els if k.startswith("module")}
        assert rs_mods == py_mods

    # 2. Relations (`call` + `import_site`, accounting for superseded Base rows;
    # Rust intentionally writes `source_call` into `code.code_relation` whereas Python omits it).
    py_rels = {
        rid: (src, tgt, kind, json.loads(body))
        for rid, src, tgt, kind, body in py_conn.execute(
            "SELECT id, source, target, kind, body FROM relation WHERE kind != 'source_call'"
        )
    }
    rs_rels = {
        rid: (src, tgt, kind, resolution, json.loads(body))
        for rid, src, tgt, kind, resolution, body in rs_conn.execute(
            "SELECT id, source, target, kind, resolution, body FROM main.relation "
            "WHERE kind IN ('call', 'import_site', 'inferred_receiver') "
            "AND id NOT IN (SELECT id FROM code.code_superseded_relation) "
            "UNION ALL "
            "SELECT id, source, target, kind, resolution, body FROM code.code_relation "
            "WHERE kind != 'source_call'"
        )
    }
    missing = sorted(set(py_rels) - set(rs_rels))
    assert not missing, f"missing from Rust: {missing[:10]}"
    extra_rels = set(rs_rels) - set(py_rels)
    if extra_rels:
        assert allow_verification_base_diffs, f"extra relations in Rust: {sorted(extra_rels)[:10]}"
        code_rel_ids = {r[0] for r in rs_conn.execute("SELECT id FROM code.code_relation")}
        assert not (extra_rels & code_rel_ids), (
            f"extra relations in code.code_relation: {sorted(extra_rels & code_rel_ids)[:10]}"
        )
        assert len(extra_rels) <= 32, f"unexpectedly many verification extras: {len(extra_rels)}"
    mismatched_res = []
    main_only_ids = (
        {r[0] for r in rs_conn.execute("SELECT id FROM main.relation")}
        if allow_verification_base_diffs
        else set()
    )
    for rid, (psrc, ptgt, pkind, pbody) in py_rels.items():
        rsrc, rtgt, rkind, rres, _ = rs_rels[rid]
        if (rsrc, rtgt, rkind) != (psrc, ptgt, pkind):
            mod_to_def = rsrc.startswith("module@") and psrc.startswith("definition@")
            assert (
                allow_verification_base_diffs
                and rid in main_only_ids
                and rkind == pkind == "call"
                and (rsrc == psrc or mod_to_def)
                and (rtgt == ptgt or ptgt is None)
            ), f"relation mismatch for {rid}: {(rsrc, rtgt, rkind)} != {(psrc, ptgt, pkind)}"
        pres = pbody.get("resolution") or "declared"
        if rres != pres:
            # Base `resolved` direct calls never downgrade to `source_candidate` (AD-4412),
            # and Verification Base resolves calls that Discovery leaves `unresolved`.
            allowed_base_resolved = rres == "resolved" and (
                pres == "source_candidate"
                or (allow_verification_base_diffs and rid in main_only_ids and ptgt is None)
            )
            if not allowed_base_resolved:
                mismatched_res.append((rid, rres, pres))
    assert not mismatched_res, f"unexpected resolution mismatches: {mismatched_res[:10]}"

    # 3. `code_file` (exclude `.archkeel.json` contract nodes intentionally omitted from Rust).
    code_file_cols = (
        "path, part, language, digest, status, reason, "
        "definitions, tests, imports, calls, unlinked_calls"
    )
    py_files = {
        (path, part): (lang, digest, status, reason, defs, tests, imps, calls, unlinked)
        for (
            path,
            part,
            lang,
            digest,
            status,
            reason,
            defs,
            tests,
            imps,
            calls,
            unlinked,
        ) in py_conn.execute(f"SELECT {code_file_cols} FROM code_file")
        if path != ".archkeel.json" and not path.endswith("/.archkeel.json")
    }
    rs_files = {
        (path, part): (lang, digest, status, reason, defs, tests, imps, calls, unlinked)
        for (
            path,
            part,
            lang,
            digest,
            status,
            reason,
            defs,
            tests,
            imps,
            calls,
            unlinked,
        ) in rs_conn.execute(f"SELECT {code_file_cols} FROM code.code_file")
        if path != ".archkeel.json" and not path.endswith("/.archkeel.json")
    }
    assert rs_files == py_files

    # 4. `code_file_gap` (`disable_rustc_facts()` suppresses `rust_type_reach` in Code layer).
    py_gaps = sorted(
        (
            (path, part, obj)
            for path, part, body in py_conn.execute("SELECT path, part, body FROM code_file_gap")
            for obj in (json.loads(body),)
            if not (allow_verification_base_diffs and obj.get("subjects") == ["rust_type_reach"])
        ),
        key=lambda item: (item[0] or "", item[1] or "", json.dumps(item[2], sort_keys=True)),
    )
    rs_gaps = sorted(
        (
            (path, part, json.loads(body))
            for path, part, body in rs_conn.execute(
                "SELECT path, part, body FROM code.code_file_gap"
            )
        ),
        key=lambda item: (item[0] or "", item[1] or "", json.dumps(item[2], sort_keys=True)),
    )
    assert all(obj.get("subjects") != ["rust_type_reach"] for _, _, obj in rs_gaps)
    assert rs_gaps == py_gaps

    # 5. `code_body`.
    py_bodies = dict(py_conn.execute("SELECT id, digest FROM code_body").fetchall())
    rs_bodies = dict(rs_conn.execute("SELECT id, digest FROM code.code_body").fetchall())
    assert rs_bodies == py_bodies

    # 6. `code_coverage`.
    py_cov = py_conn.execute(
        "SELECT "
        "(SELECT count(*) FROM element WHERE json_extract(body, '$.is_test') = 1), "
        "(SELECT count(*) FROM relation WHERE kind = 'call' AND ("
        "  target IS NULL OR COALESCE(json_extract(body, '$.resolution'), 'unresolved')"
        "  NOT IN ('resolved', 'source_candidate')"
        ")), "
        "(SELECT count(*) FROM relation WHERE kind = 'call' AND target IS NOT NULL "
        " AND json_extract(body, '$.resolution') = 'source_candidate')"
    ).fetchone()
    rs_cov = rs_conn.execute(
        "SELECT test_definitions, unlinked_calls, source_candidates FROM code.code_coverage"
    ).fetchone()
    assert rs_cov == py_cov

    # 7. `code_navigation` backs upgraded `source_candidate` calls.
    nav_rows = rs_conn.execute("SELECT call_id, trust FROM code.code_navigation").fetchall()
    if rs_cov[2] > 0:
        assert len(nav_rows) > 0
        assert all(trust == "linked" for _, trust in nav_rows)


def test_archkeel_system_code_store_parity_and_size(core_binary: Path, tmp_path: Path) -> None:
    """ArchKeel system Verification+Code invariants, size vs Python, and Code-table parity."""
    project = ProjectRoot.of(ROOT, "src/archkeel/archkeel.toml")
    cache_dir = tmp_path / "rust-code-cache"
    py_db = _run_py_code_index(core_binary, tmp_path, project, system=True)
    receipt, rs_base_db = _run_rust_base_store(
        core_binary,
        cache_dir,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": str(ROOT),
            "config": "src/archkeel/archkeel.toml",
            "system": True,
            "explorer": True,
            "topology": True,
            "code_index": True,
        },
    )
    code_receipt = receipt["code_store"]
    rs_code_db = Path(code_receipt["store_path"])
    assert rs_code_db.is_file()
    code_bytes = rs_code_db.stat().st_size
    assert code_receipt["bytes"] == code_bytes
    code_mb = code_bytes / (1024 * 1024)
    py_mb = py_db.stat().st_size / (1024 * 1024)
    print(
        f"ArchKeel system Verification Code store size: {code_bytes} B ({code_mb:.2f} MB) "
        f"[Python monolithic: {py_mb:.2f} MB]"
    )
    assert code_bytes < py_db.stat().st_size

    py_conn = sqlite3.connect(py_db)
    rs_conn = _open_rust_union(rs_base_db, rs_code_db)
    try:
        _assert_code_invariants(rs_conn, "verification")
        _assert_code_tables_parity(
            py_conn,
            rs_conn,
            full_element_parity=False,
            allow_verification_base_diffs=True,
        )
    finally:
        py_conn.close()
        rs_conn.close()


def test_httpx_discovery_code_store_parity(core_binary: Path, tmp_path: Path) -> None:
    """Discovery+Code store on encode/httpx matches Python code_index=True."""
    raw_src = os.environ.get("ARCHKEEL_HTTPX_SOURCE", "").strip()
    if not raw_src:
        pytest.skip("set ARCHKEEL_HTTPX_SOURCE to an encode/httpx checkout to run Code parity")
    httpx_root = Path(raw_src).resolve()
    head = subprocess.run(
        ["git", "-C", str(httpx_root), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    assert head == _HTTPX_COMMIT

    project = ProjectRoot.of(httpx_root, "archkeel.toml")
    cache_dir = tmp_path / "rust-httpx-code-cache"
    py_db = _run_py_code_index(core_binary, tmp_path, project, system=False)
    receipt, rs_base_db = _run_rust_base_store(
        core_binary,
        cache_dir,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "discovery",
            "root": str(httpx_root),
            "config": "archkeel.toml",
            "config_optional": True,
            "discover_root": True,
            "code_index": True,
            "explorer": True,
        },
    )
    code_receipt = receipt["code_store"]
    rs_code_db = Path(code_receipt["store_path"])
    assert rs_code_db.is_file()
    code_bytes = rs_code_db.stat().st_size
    assert code_receipt["bytes"] == code_bytes
    print(f"HTTPX Discovery Code store size: {code_bytes} B ({code_bytes / (1024 * 1024):.2f} MB)")

    py_conn = sqlite3.connect(py_db)
    rs_conn = _open_rust_union(rs_base_db, rs_code_db)
    try:
        _assert_code_invariants(rs_conn, "discovery")
        _assert_code_tables_parity(py_conn, rs_conn, full_element_parity=True)
    finally:
        py_conn.close()
        rs_conn.close()
