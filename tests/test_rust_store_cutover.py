# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression guards for the unified Rust format-26 Base + Code store cutover (D1-D4)."""

from __future__ import annotations

import shutil
import sqlite3
from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.exchange.core_binary import locate_core
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.publish.current_store import TargetRefused, current_store
from archkeel.explorer.publish.prepare import prepare_target
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import open_code_store, open_snapshot


def test_target_refused_preserves_exact_main_message(tmp_path: Path) -> None:
    """D4: a refused contract tree must deliver the exact structured issues to CLI and MCP."""
    import json
    import subprocess
    import sys

    bad_root = tmp_path / "bad-target"
    bad_root.mkdir()
    (bad_root / ".archkeel.json").write_text('{"schema": "not-a-contract"}\n', encoding="utf-8")
    with ExitStack() as lease, pytest.raises(TargetRefused) as caught:
        prepare_target(bad_root, lease, locate_core())
    assert str(caught.value) == "the Core refused the contract tree"
    assert len(caught.value.issues) == 1
    issue = caught.value.issues[0]
    assert issue["kind"] == "invalid_node"
    assert issue["path"] == ".archkeel.json"
    assert issue["component_id"] is None
    assert "RETIRED FORMAT" in issue["message"]
    assert "not-a-contract" in issue["message"]

    # Verify CLI JSON & text paths carry the exact structured issue and refusal guidance.
    cli_entry = [
        sys.executable,
        "-c",
        "import sys; from archkeel.cli import main; raise SystemExit(main(sys.argv[1:]))",
    ]
    cli_json_proc = subprocess.run(
        [*cli_entry, "explore", "--root", str(bad_root), "--target", "--json"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert cli_json_proc.returncode == 2
    cli_json = json.loads(cli_json_proc.stdout)
    assert cli_json["outcome"] == "command_refused"
    assert cli_json["issues"] == list(caught.value.issues)

    cli_text_proc = subprocess.run(
        [*cli_entry, "explore", "--root", str(bad_root), "--target"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert cli_text_proc.returncode == 2
    expected_detail = f"{issue['kind']}: {issue['path']}: {issue['message']}"
    assert expected_detail in cli_text_proc.stdout
    assert "fix the contract issues above; run `archkeel contract edit --help`." in (
        cli_text_proc.stdout
    )

    # Verify MCP server exit path prints the exact structured issues.
    mcp_proc = subprocess.run(
        [sys.executable, "-m", "archkeel.explorer.mcp", "--root", str(bad_root), "--target"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert mcp_proc.returncode == 2
    assert json.loads(mcp_proc.stderr)["issues"] == list(caught.value.issues)


def _make_minimal_base(path: Path, *, fmt: int = CURRENT_STORE_FORMAT) -> Path:
    """Create a tiny valid format-26 Base SQLite store for negative open_snapshot checks."""
    conn = sqlite3.connect(path)
    conn.execute(f"PRAGMA user_version = {fmt}")
    conn.execute(
        "CREATE TABLE snapshot_meta(format_version INTEGER, layer TEXT, artifact_kind TEXT, "
        "evidence_key TEXT, decision_key TEXT, code_key TEXT, compiler_evidence_key TEXT, "
        "eval_build TEXT, root TEXT, contract_revision TEXT, contract_digest TEXT, "
        "built_at_head TEXT, built_dirty INTEGER, system_id TEXT, system_name TEXT, "
        "limitations_recorded INTEGER, config_path TEXT, system_mode INTEGER, complete INTEGER)"
    )
    conn.execute(
        "INSERT INTO snapshot_meta VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            fmt,
            "base",
            "discovery",
            "a" * 64,
            "b" * 64,
            None,
            None,
            "test",
            str(path.parent),
            None,
            None,
            "head",
            0,
            None,
            None,
            1,
            "archkeel.toml",
            0,
            1,
        ),
    )
    conn.commit()
    conn.close()
    return path


def _make_minimal_code(
    path: Path, *, evidence_key: str = "a" * 64, layer: str = "code", complete: int = 1
) -> Path:
    conn = sqlite3.connect(path)
    conn.execute(f"PRAGMA user_version = {CURRENT_STORE_FORMAT}")
    conn.execute(
        "CREATE TABLE snapshot_meta(format_version INTEGER, layer TEXT, evidence_key TEXT, "
        "complete INTEGER)"
    )
    conn.execute(
        "INSERT INTO snapshot_meta VALUES (?,?,?,?)",
        (CURRENT_STORE_FORMAT, layer, evidence_key, complete),
    )
    conn.commit()
    conn.close()
    return path


def test_open_snapshot_refuses_legacy_and_incomplete_stores(tmp_path: Path) -> None:
    """Only complete format-26 Base stores matching their filename decision_key open read-only."""
    good = _make_minimal_base(tmp_path / f"{'b' * 64}.sqlite3")
    with open_snapshot(good) as db:
        with pytest.raises(sqlite3.OperationalError):
            db.execute("CREATE TABLE nope(x INT)")

    wrong_name = tmp_path / f"{'c' * 64}.sqlite3"
    shutil.copy2(good, wrong_name)
    with pytest.raises(ValueError, match="identity mismatch"), open_snapshot(wrong_name):
        pass

    old_fmt = _make_minimal_base(tmp_path / "old.sqlite3", fmt=CURRENT_STORE_FORMAT - 1)
    with pytest.raises(ValueError, match="unsupported Explorer snapshot format"):
        with open_snapshot(old_fmt):
            pass

    mismatched_meta = _make_minimal_base(tmp_path / "mismatch.sqlite3")
    conn = sqlite3.connect(mismatched_meta)
    conn.execute("UPDATE snapshot_meta SET format_version = ?", (CURRENT_STORE_FORMAT - 1,))
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="incomplete Explorer snapshot"):
        with open_snapshot(mismatched_meta):
            pass

    incomplete = _make_minimal_base(tmp_path / "incomplete.sqlite3")
    conn = sqlite3.connect(incomplete)
    conn.execute("UPDATE snapshot_meta SET complete = 0")
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="incomplete Explorer snapshot"):
        with open_snapshot(incomplete):
            pass

    wrong_layer = _make_minimal_base(tmp_path / "wrong_layer.sqlite3")
    conn = sqlite3.connect(wrong_layer)
    conn.execute("UPDATE snapshot_meta SET layer = 'code'")
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="unsupported Explorer snapshot layer"):
        with open_snapshot(wrong_layer):
            pass


def test_open_code_store_refuses_mismatched_evidence_or_layer(tmp_path: Path) -> None:
    """Attached Code stores must be complete format-26 deltas matching Base evidence_key."""
    base = _make_minimal_base(tmp_path / f"{'b' * 64}.sqlite3")
    good_code = _make_minimal_code(tmp_path / "good_code.sqlite3")
    with open_code_store(base, good_code) as db:
        row = db.execute("SELECT layer FROM code.snapshot_meta").fetchone()
        assert row["layer"] == "code"

    bad_ev = _make_minimal_code(tmp_path / "bad_ev.sqlite3", evidence_key="f" * 64)
    with pytest.raises(ValueError, match="does not match Base store"):
        with open_code_store(base, bad_ev):
            pass

    bad_layer = _make_minimal_code(tmp_path / "bad_layer.sqlite3", layer="base")
    with pytest.raises(ValueError, match="does not match Base store"):
        with open_code_store(base, bad_layer):
            pass

    incomplete_code = _make_minimal_code(tmp_path / "incomplete_code.sqlite3", complete=0)
    with pytest.raises(ValueError, match="does not match Base store"):
        with open_code_store(base, incomplete_code):
            pass


def test_discovery_store_emits_store_layers_and_freshness(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Q20: Base answers expose `store_layers` and never collide with Target `layers`."""
    import os

    httpx_env = os.environ.get("ARCHKEEL_HTTPX_SOURCE")
    if not httpx_env or not Path(httpx_env).is_dir():
        pytest.skip("ARCHKEEL_HTTPX_SOURCE not configured")
    httpx = Path(httpx_env)
    store = current_store(
        ProjectRoot.of(httpx, None),
        locate_core(),
        discovery=True,
        system=False,
        code_layer=False,
        cache=tmp_path,
    )
    assert store.base_path.is_file()
    overview = query(store.base_path, httpx, "overview", {}, current=store.identity())
    assert overview["store_layers"] == {
        "present": ["base"],
        "code": "not_requested",
        "code_error": None,
    }
    limitations = query(
        store.base_path, httpx, "limitations", {"limit": 5}, current=store.identity()
    )
    assert limitations["freshness"] == "fresh"
    assert limitations["store_layers"]["present"] == ["base"]
    # Non-matching identity must report stale, never fresh.
    stale_id = type(store.identity())("other-head", "0" * 64, "1" * 64)
    stale = query(store.base_path, httpx, "limitations", {"limit": 5}, current=stale_id)
    assert stale["freshness"] == "stale"


def test_cached_probe_preserves_missing_layers_and_cache_root(tmp_path: Path) -> None:
    from archkeel.explorer.publish import current_store

    root = Path(__file__).resolve().parents[1] / "fixtures" / "H-typescript"
    binary = locate_core()
    project = ProjectRoot.of(root, None)
    cache = tmp_path / "stores"
    missing = current_store.StoreState.MISSING
    fresh = current_store.StoreState.FRESH

    def probe(
        directory: Path, cached: bool
    ) -> tuple[current_store.StoreState, current_store.StoreState]:
        _, base, code = current_store._call_check_identity(
            project, binary, discovery=False, system=False, cache_root=directory, cached=cached
        )
        return base, code

    assert probe(cache, False) == (missing, missing)
    assert probe(cache, True) == (missing, missing)
    current_store.current_store(project, binary, discovery=False, cache=cache, cached=True)
    assert probe(cache, True) == (fresh, missing)
    assert probe(cache, True) == (fresh, missing)
    assert probe(tmp_path / "empty", True) == (missing, missing)


def test_publication_refuses_a_source_edit_after_the_probe(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.exchange.core_json import CoreError
    from archkeel.explorer.publish import current_store as publisher

    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)
    cache = tmp_path / "cache"
    monkeypatch.setattr(publisher, "_monotonic", lambda: 1.0)
    publisher._call_check_identity(
        project, binary, discovery=False, system=False, cache_root=cache, cached=False
    )
    (root / "src/a.py").write_text("value = 42\n")
    with pytest.raises(CoreError, match="tree changed during store publication"):
        publisher.current_store(project, binary, discovery=False, cache=cache, cached=True)
