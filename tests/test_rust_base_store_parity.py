# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Temporary PR 3 parity tests: Rust Base store writer vs Python populate() (deleted in PR 7)."""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
from pathlib import Path

import pytest
from rust_base_store_parity_helpers import (
    _assert_elements_parity,
    _assert_locations_parity,
    _assert_relations_parity,
    _assert_slim_invariants,
    _assert_system_map_parity,
    _assert_verification_parity,
    _jrows,
    _run_py_discovery,
    _run_py_target,
    _run_py_verification,
    _run_rust_base_store,
)

from archkeel.exchange.core_binding import ProjectRoot

ROOT = Path(__file__).parents[1]
_MAX_ARCHKEEL_BASE_BYTES = 145 * 1024 * 1024
_HTTPX_COMMIT = "e347fb5e93b91f7cf63a575f595f33db8d90fe20"


def test_archkeel_system_verification_base_store_parity_and_size(
    core_binary: Path, tmp_path: Path
) -> None:
    """ArchKeel system verification Base store matches Python populate() and stays <= 145 MB."""
    project = ProjectRoot.of(ROOT, "src/archkeel/archkeel.toml")
    cache_dir = tmp_path / "rust-cache"
    py_db = _run_py_verification(core_binary, tmp_path, project, system=True)
    receipt, rs_db = _run_rust_base_store(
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
        },
    )
    size_bytes = rs_db.stat().st_size
    assert receipt["bytes"] == size_bytes
    print(f"ArchKeel system Base store size: {size_bytes} B ({size_bytes / (1024 * 1024):.2f} MB)")
    assert size_bytes <= _MAX_ARCHKEEL_BASE_BYTES, (
        f"ArchKeel Base store size {size_bytes / (1024 * 1024):.2f} MB exceeded 145 MB"
    )

    py_conn = sqlite3.connect(py_db)
    rs_conn = sqlite3.connect(rs_db)
    try:
        _assert_slim_invariants(rs_conn, "verification")
        assert rs_conn.execute("SELECT count(*) FROM contract_revision").fetchone()[0] == 0
        _assert_locations_parity(py_conn, rs_conn)
        _assert_elements_parity(py_conn, rs_conn)
        _assert_relations_parity(py_conn, rs_conn)
        _assert_system_map_parity(py_conn, rs_conn)
        _assert_verification_parity(py_conn, rs_conn)
    finally:
        py_conn.close()
        rs_conn.close()


def test_archkeel_target_base_store_parity(core_binary: Path, tmp_path: Path) -> None:
    """Target mode (`contract_v2`) Base store matches Python publish_target()."""
    cache_dir = tmp_path / "rust-target-cache"
    py_db = _run_py_target(core_binary, tmp_path, ROOT)
    _, rs_db = _run_rust_base_store(
        core_binary,
        cache_dir,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "contract_v2",
            "root": str(ROOT),
            "config": "archkeel.toml",
        },
    )
    py_conn = sqlite3.connect(py_db)
    rs_conn = sqlite3.connect(rs_db)
    try:
        _assert_slim_invariants(rs_conn, "target")
        py_rev = py_conn.execute(
            "SELECT digest, files, rules, declarations FROM contract_revision"
        ).fetchone()
        rs_rev = rs_conn.execute(
            "SELECT digest, files_json, rules_json, declarations_json FROM contract_revision"
        ).fetchone()
        assert rs_rev[0] == py_rev[0]
        assert json.loads(rs_rev[1]) == json.loads(py_rev[1])
        assert json.loads(rs_rev[2]) == json.loads(py_rev[2])
        assert json.loads(rs_rev[3]) == json.loads(py_rev[3])
        assert _jrows(rs_conn, "SELECT body_json FROM declared_layers ORDER BY seq") == _jrows(
            py_conn, "SELECT body FROM declared_layers"
        )
        assert _jrows(rs_conn, "SELECT body_json FROM declared_uml ORDER BY seq") == _jrows(
            py_conn, "SELECT body FROM declared_uml"
        )
        assert dict(_jrows(rs_conn, "SELECT path, body_json FROM declared_document")) == dict(
            _jrows(py_conn, "SELECT path, body FROM declared_document")
        )
        _assert_elements_parity(py_conn, rs_conn)
        _assert_relations_parity(py_conn, rs_conn)
        _assert_system_map_parity(py_conn, rs_conn)
    finally:
        py_conn.close()
        rs_conn.close()


def test_httpx_discovery_base_store_parity(core_binary: Path, tmp_path: Path) -> None:
    """Discovery mode (`code_index=False`) on encode/httpx matches Python populate()."""
    raw_src = os.environ.get("ARCHKEEL_HTTPX_SOURCE", "").strip()
    if not raw_src:
        pytest.skip("set ARCHKEEL_HTTPX_SOURCE to an encode/httpx checkout to run Discovery parity")
    httpx_root = Path(raw_src).resolve()
    head = subprocess.run(
        ["git", "-C", str(httpx_root), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    assert head == _HTTPX_COMMIT

    project = ProjectRoot.of(httpx_root, "archkeel.toml")
    cache_dir = tmp_path / "rust-httpx-cache"
    py_db = _run_py_discovery(core_binary, tmp_path, project)
    _, rs_db = _run_rust_base_store(
        core_binary,
        cache_dir,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "discovery",
            "root": str(httpx_root),
            "config": "archkeel.toml",
            "config_optional": True,
            "discover_root": True,
            "code_index": False,
            "explorer": True,
        },
    )
    py_conn = sqlite3.connect(py_db)
    rs_conn = sqlite3.connect(rs_db)
    try:
        _assert_slim_invariants(rs_conn, "discovery")
        assert rs_conn.execute("SELECT count(*) FROM verification_summary").fetchone()[0] == 0
        assert rs_conn.execute("SELECT count(*) FROM contract_revision").fetchone()[0] == 0
        _assert_locations_parity(py_conn, rs_conn)
        _assert_elements_parity(py_conn, rs_conn)
        _assert_relations_parity(py_conn, rs_conn)
        _assert_system_map_parity(py_conn, rs_conn)
    finally:
        py_conn.close()
        rs_conn.close()
