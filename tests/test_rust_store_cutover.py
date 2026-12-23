# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression guards for the unified Rust Base + Code store cutover (D1-D4)."""

from __future__ import annotations

import shutil
import sqlite3
from contextlib import ExitStack
from pathlib import Path

import pytest
from mcp_support import refused_target

from archkeel.exchange.core_binary import locate_core
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.publish.current_store import CodeIdentity, current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity, open_code_store, open_snapshot


def test_target_refused_preserves_exact_main_message(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """D4: the CLI must deliver the exact structured issues and refusal guidance."""
    import json
    import subprocess
    import sys

    bad_root, refusal = refused_target(tmp_path, release_core, monkeypatch)
    assert str(refusal) == "the Core refused the contract tree"
    assert len(refusal.issues) == 1
    issue = refusal.issues[0]
    assert issue["kind"] == "invalid_node"
    assert issue["path"] == ".archkeel.json"
    assert issue["component_id"] is None
    assert "RETIRED FORMAT" in issue["message"]
    assert "not-a-contract" in issue["message"]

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
    assert cli_json["issues"] == list(refusal.issues)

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


def _minimal_store(
    path: Path,
    schema: str,
    *,
    evidence_key: str = "a" * 64,
    layer: str = "base",
    fmt: int = CURRENT_STORE_FORMAT,
    complete: int = 1,
) -> Path:
    with sqlite3.connect(path) as db:
        db.executescript(schema)
        db.execute(f"PRAGMA user_version = {fmt}")
        db.execute(
            "INSERT INTO snapshot_meta(format_version, layer, artifact_kind, evidence_key, "
            "decision_key, root, built_at_head, complete) VALUES (?, ?, 'discovery', "
            "?, ?, ?, 'head', ?)",
            (fmt, layer, evidence_key, "b" * 64, str(path.parent), complete),
        )
    return path


def test_open_snapshot_refuses_legacy_and_incomplete_stores(
    tmp_path: Path, native_schema: str
) -> None:
    """Only complete Base stores matching their filename decision_key open read-only."""
    good = _minimal_store(tmp_path / f"{'b' * 64}.sqlite3", native_schema)
    with open_snapshot(good) as db:
        with pytest.raises(sqlite3.OperationalError):
            db.execute("CREATE TABLE nope(x INT)")

    wrong_name = tmp_path / f"{'c' * 64}.sqlite3"
    shutil.copy2(good, wrong_name)
    with pytest.raises(ValueError, match="identity mismatch"), open_snapshot(wrong_name):
        pass

    old_fmt = _minimal_store(tmp_path / "old.sqlite3", native_schema, fmt=CURRENT_STORE_FORMAT - 1)
    with pytest.raises(ValueError, match="unsupported Explorer snapshot format"):
        with open_snapshot(old_fmt):
            pass

    mismatched_meta = _minimal_store(tmp_path / "mismatch.sqlite3", native_schema)
    conn = sqlite3.connect(mismatched_meta)
    conn.execute("UPDATE snapshot_meta SET format_version = ?", (CURRENT_STORE_FORMAT - 1,))
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="incomplete Explorer snapshot"):
        with open_snapshot(mismatched_meta):
            pass

    incomplete = _minimal_store(tmp_path / "incomplete.sqlite3", native_schema)
    conn = sqlite3.connect(incomplete)
    conn.execute("UPDATE snapshot_meta SET complete = 0")
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="incomplete Explorer snapshot"):
        with open_snapshot(incomplete):
            pass

    wrong_layer = _minimal_store(tmp_path / "wrong_layer.sqlite3", native_schema)
    conn = sqlite3.connect(wrong_layer)
    conn.execute("UPDATE snapshot_meta SET layer = 'code'")
    conn.commit()
    conn.close()
    with pytest.raises(ValueError, match="unsupported Explorer snapshot layer"):
        with open_snapshot(wrong_layer):
            pass


def test_open_code_store_refuses_mismatched_evidence_or_layer(
    tmp_path: Path, native_schemas: tuple[str, str]
) -> None:
    """Attached Code stores must be complete deltas matching Base evidence_key."""
    native_schema, code_schema = native_schemas
    base = _minimal_store(tmp_path / f"{'b' * 64}.sqlite3", native_schema)
    good_code = _minimal_store(tmp_path / "good_code.sqlite3", code_schema, layer="code")
    with open_code_store(base, good_code) as db:
        row = db.execute("SELECT layer FROM code.snapshot_meta").fetchone()
        assert row["layer"] == "code"

    bad_ev = _minimal_store(
        tmp_path / "bad_ev.sqlite3", code_schema, layer="code", evidence_key="f" * 64
    )
    with pytest.raises(ValueError, match="does not match Base store"):
        with open_code_store(base, bad_ev):
            pass

    bad_layer = _minimal_store(tmp_path / "bad_layer.sqlite3", code_schema, layer="base")
    with pytest.raises(ValueError, match="does not match Base store"):
        with open_code_store(base, bad_layer):
            pass

    incomplete_code = _minimal_store(
        tmp_path / "incomplete_code.sqlite3", code_schema, layer="code", complete=0
    )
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
    unknown = query(store.base_path, httpx, "limitations", {"limit": 5})
    assert unknown["freshness"] == "unknown"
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


@pytest.mark.parametrize("code_layer", [False, True])
def test_content_cache_reuses_the_snapshot_identity_after_an_empty_commit(
    tmp_path: Path, code_layer: bool
) -> None:
    from test_explorer_identity_freshness import _init_repo

    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)
    cache = tmp_path / "cache"
    original = current_store(project, binary, discovery=False, cache=cache)
    live_head = _commit_unchanged_tree(root)
    assert live_head != original.identity().revision

    with ExitStack() as lease:
        next_store = current_store(
            project, binary, discovery=False, cache=cache, code_layer=code_layer, lease=lease
        )
        assert next_store.base_path == original.base_path
        assert next_store.identity() == original.identity()
        if code_layer:
            assert next_store.code_path is not None
            with open_code_store(next_store.base_path, next_store.code_path, next_store.identity()):
                pass
        else:
            assert next_store.code_path is None
            with open_snapshot(next_store.base_path, next_store.identity()):
                pass


def test_verification_refresh_keeps_the_leased_snapshot_and_reuses_the_revision(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.explorer.publish.prepare import prepare_snapshot

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)
    with ExitStack() as lease:
        old, before = prepare_snapshot(project, binary, observed=False, lease=lease)
        head = _commit_unchanged_tree(root)
        new, after = prepare_snapshot(project, binary, observed=False, lease=lease)
        assert old != new
        assert after == SnapshotIdentity(head, before.contract, before.source)
        with open_snapshot(old, before), open_snapshot(new, after):
            assert query(old, root, "verdict", {}, current=after)["freshness"] == "stale"
            assert query(new, root, "verdict", {}, current=after)["freshness"] == "fresh"
        assert prepare_snapshot(project, binary, observed=False) == (new, after)


def test_system_rescan_before_the_next_search_preserves_code_handles(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.explorer.code.operations import open_code_tools
    from archkeel.explorer.publish.prepare import prepare_snapshot
    from archkeel.git.repository import prepare_disposable_git

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    shutil.copytree(Path(__file__).resolve().parents[1] / "fixtures/U-mixed", root)
    prepare_disposable_git(root)
    project = ProjectRoot.of(root, None)
    with ExitStack() as lease:
        api = open_code_tools(project, release_core, True, None, lease)
        answer = api.code_search("p.x.run", wait=True)
        (hit,) = answer["items"]
        head = _commit_unchanged_tree(root)
        _, verified = prepare_snapshot(
            project, release_core, observed=False, system=True, lease=lease
        )
        assert verified.revision == head
        assert api.code_source(answer["snapshot"], hit["reference"])["path"] == hit["path"]
        assert api.code_search("p.x.run", wait=True)["snapshot"] == answer["snapshot"]


def _commit_unchanged_tree(root: Path) -> str:
    import subprocess

    subprocess.run(
        [
            "git",
            "-c",
            "user.email=test@example.com",
            "-c",
            "user.name=Test",
            "commit",
            "--allow-empty",
            "-qm",
            "empty commit",
        ],
        cwd=root,
        check=True,
    )
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()


@pytest.mark.parametrize("with_identity", [False, True])
def test_code_analysis_reuses_artifact_after_an_empty_commit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, with_identity: bool
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.explorer.code import impact

    root, binary = _init_repo(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "identity-cache"))
    analysis = impact._CodeAnalysis(
        ProjectRoot.of(root, None), binary, False, None, tmp_path / "cache"
    )
    with ExitStack() as lease:
        lease.callback(analysis.close)
        original = analysis.current()
        with open_code_store(*original) as db:
            stored_head = db.execute("SELECT built_at_head FROM main.snapshot_meta").fetchone()[0]
        live_head = _commit_unchanged_tree(root)
        assert live_head != stored_head
        identity, _ = analysis._identity()
        assert identity.base.revision == live_head
        reopened = analysis.current(identity if with_identity else None)
        assert reopened == original
        with open_code_store(*reopened) as db:
            assert (
                db.execute("SELECT built_at_head FROM main.snapshot_meta").fetchone()[0]
                == stored_head
            )

        def unexpected_prepare(*args: object, **kwargs: object) -> None:
            pytest.fail("the active Code store already matches the live identity")

        monkeypatch.setattr(impact, "prepare_code_index", unexpected_prepare)
        assert analysis.current(identity) == reopened


def test_code_analysis_refuses_a_source_edit_before_preparation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.explorer.code import impact
    from archkeel.explorer.publish import current_store as publisher

    root, binary = _init_repo(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "identity-cache"))
    # Expire the check at once, so that preparation measures the edited tree.
    monkeypatch.setattr(publisher, "_FRESHNESS_TTL_SECONDS", 0)
    analysis = impact._CodeAnalysis(
        ProjectRoot.of(root, None), binary, False, None, tmp_path / "cache"
    )
    prepare = impact.prepare_code_index

    def edit_before_preparation(
        project: ProjectRoot,
        binary: Path,
        lease: ExitStack,
        *,
        cache: Path | None,
        system: bool = False,
        cached: bool = False,
    ) -> tuple[Path, Path, CodeIdentity]:
        (root / "src/a.py").write_text("value = 42\n")
        return prepare(project, binary, lease, cache=cache, system=system, cached=cached)

    monkeypatch.setattr(impact, "prepare_code_index", edit_before_preparation)
    with ExitStack() as lease:
        lease.callback(analysis.close)
        with pytest.raises(ValueError, match="sources changed while publishing the code index"):
            analysis.current()


def test_repository_comparison_reuses_both_artifacts_after_empty_commits(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.explorer.code.impact import _CodeAnalysis

    root, binary = _init_repo(tmp_path / "worktree")
    peer, _ = _init_repo(tmp_path / "peer")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "identity-cache"))
    analysis = _CodeAnalysis(ProjectRoot.of(root, None), binary, False, None, tmp_path / "cache")
    with ExitStack() as lease:
        lease.callback(analysis.close)
        old = analysis.compare_graphs("repository", "", "", [], [], peer)
        old_base, old_target = old["base"], old["target"]
        assert isinstance(old_base, str) and isinstance(old_target, str)
        with open_code_store(*analysis._bound(old_base)) as db:
            peer_stored_head = db.execute(
                "SELECT built_at_head FROM main.snapshot_meta"
            ).fetchone()[0]
        with open_code_store(*analysis._bound(old_target)) as db:
            root_stored_head = db.execute(
                "SELECT built_at_head FROM main.snapshot_meta"
            ).fetchone()[0]
        assert _commit_unchanged_tree(peer) != peer_stored_head
        assert _commit_unchanged_tree(root) != root_stored_head

        new = analysis.compare_graphs("repository", "", "", [], [], peer)
        assert new.pop("freshness_checked_at")
        assert old.pop("freshness_checked_at")
        assert new == old


@pytest.mark.parametrize("changed_peer", [False, True])
def test_repository_comparison_refuses_a_head_change_during_comparison(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, changed_peer: bool
) -> None:
    from test_explorer_identity_freshness import _init_repo

    from archkeel.explorer.code import impact
    from archkeel.explorer.records.locations import Row

    root, binary = _init_repo(tmp_path / "worktree")
    peer, _ = _init_repo(tmp_path / "peer")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "identity-cache"))
    analysis = impact._CodeAnalysis(
        ProjectRoot.of(root, None), binary, False, None, tmp_path / "cache"
    )
    compare = impact.compare

    def change_during_comparison(
        before: sqlite3.Connection, after: sqlite3.Connection, kinds: list[str], paths: list[str]
    ) -> Row:
        result = compare(before, after, kinds, paths)
        _commit_unchanged_tree(peer if changed_peer else root)
        return result

    monkeypatch.setattr(impact, "compare", change_during_comparison)
    with ExitStack() as lease:
        lease.callback(analysis.close)
        with pytest.raises(ValueError, match="worktree changed during the comparison"):
            analysis.compare_graphs("repository", "", "", [], [], peer)


def test_code_store_rejects_an_identity_without_scan_context(
    tmp_path: Path, native_schemas: tuple[str, str]
) -> None:
    base = _minimal_store(tmp_path / "base.sqlite3", native_schemas[0])
    code = _minimal_store(tmp_path / "code.sqlite3", native_schemas[1], layer="code")
    with open_code_store(base, code) as db:
        assert db.execute("SELECT evidence_key FROM code.snapshot_meta").fetchone()[0] == "a" * 64
    with sqlite3.connect(base) as writer:
        writer.execute("UPDATE snapshot_meta SET config_path=''")
    with pytest.raises(ValueError, match="snapshot context"), open_code_store(base, code):
        pass
