# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer snapshots, integrity and source scope."""

import json
import shutil
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path

import pytest
from core_support import HONEST, case_root, run
from corpus_support import Case, materialized
from shop_system import SHOP_PART, shop_alone
from test_explorer_identity import _store
from test_explorer_identity_freshness import _init_repo
from test_explorer_verdict import ENTITIES, SHOP, _honest_with_test_file, _plants, _validate, _view

from archkeel.cli import core_only
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import current_store
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import (
    _lease,
    _lock,
    open_snapshot,
)

CONFIG = "archkeel.toml"  # the config of the honest corpus project


def test_copied_snapshot_freshness_is_independent_of_the_default_cache(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "empty"))
    root, binary = _init_repo(tmp_path)
    original = current_store.current_store(
        ProjectRoot.of(root, None), binary, discovery=False, cache=tmp_path / "stores"
    )
    copy = shutil.copyfile(original.base_path, tmp_path / "copy.sqlite3")
    before = current_store.check_store_identity(copy, root, binary)
    (root / "src/a.py").write_text("value = 42\n")
    after = current_store.check_store_identity(copy, root, binary)

    assert before is not None and before.identity() == original.identity()
    assert after is not None and after.identity().source != original.identity().source
    assert (before.state, after.state) == (
        current_store.StoreState.FRESH,
        current_store.StoreState.STALE,
    )
    assert current_store.check_store_identity(tmp_path / "absent.sqlite3", root, binary) is None


@pytest.mark.usefixtures("studio_assets")
def test_mutated_snapshot_never_verifies_and_explore_scans_again(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("shop", SHOP, files=_plants())) as root:
        project = ProjectRoot.of(shop_alone(root), SHOP_PART)
        path, identity = publisher._prepare_snapshot(project, release_core, observed=False)
        checked = current_store.check_store_identity(path, root, release_core)
        assert checked is not None
        current = checked.identity()
        assert current == identity
        assert query(path, root, "verdict", {}, current=current)["status"] == "FAIL"
        tampered_copy = tmp_path / "tampered-copy.sqlite3"
        tampered_copy.write_bytes(path.read_bytes())
        with sqlite3.connect(tampered_copy) as db:
            db.execute("UPDATE verification_summary SET status='PASS',exit_code=0")

        tampered = query(tampered_copy, root, "verify", {}, current=current)
        assert tampered["exit_code"] != 0
        assert tampered["verdict"]["status"] == "PASS"
        assert tampered["verdict"]["freshness"] == "fresh"
        source = root / ENTITIES
        original = source.read_text()
        source.write_text(original + "\n# change the source\n")
        changed_chk = current_store.check_store_identity(path, root, release_core)
        assert changed_chk is not None
        changed = changed_chk.identity()
        stale = query(tampered_copy, root, "verify", {}, current=changed)
        assert stale["exit_code"] != 0 and stale["verdict"]["freshness"] == "stale"
        source.write_text(original)

        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), tampered_copy, root, lambda: current)
        assert registered["verify"]()["exit_code"] != 0
        with _ExplorerServer(tampered_copy, root, 0, fingerprint=lambda: current) as server:
            with ThreadPoolExecutor() as pool:
                running = pool.submit(server.serve_forever)
                try:
                    client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                    client.request("GET", "/api/verify")
                    assert json.loads(client.getresponse().read())["exit_code"] != 0
                finally:
                    server.shutdown()
                    running.result(timeout=3)

        with open_snapshot(tampered_copy, identity), open_snapshot(tampered_copy, identity):
            with ThreadPoolExecutor() as pool:
                running = pool.submit(
                    publisher._prepare_snapshot, project, release_core, observed=False
                )
                again, _ = running.result(timeout=10)
            assert query(tampered_copy, root, "verdict", {}, current=current)["status"] == "PASS"
        assert again != tampered_copy
        verdict = query(again, root, "verdict", {}, current=current)
        assert verdict["status"] == "FAIL" and verdict["freshness"] == "fresh"
        assert query(again, root, "verify", {}, current=current)["exit_code"] != 0
        monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
        code, result = run("validate", "--config", SHOP_PART, "--root", str(root))
        assert code == 1 and result["status"] == "FAIL"
    with case_root(HONEST) as root:
        code, result = run("validate", "--root", str(root))
        assert code == 0 and result["status"] == "PASS"


@pytest.mark.parametrize("pinned", [False, True])
def test_snapshot_handoff_blocks_eviction_only_while_pinned(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, pinned: bool
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("shop", SHOP, files=_plants())) as root, ExitStack() as lease:
        project = ProjectRoot.of(shop_alone(root), SHOP_PART)
        original = current_store.publish_rust_store

        def pressure(*args, **kwargs):
            base_path, code_path, ident = original(*args, **kwargs)

            def try_eviction():
                with _lock(_lease(base_path), exclusive=True):
                    base_path.unlink()

            with ThreadPoolExecutor() as pool:
                task = pool.submit(try_eviction)
                if pinned:
                    with pytest.raises(sqlite3.OperationalError) as busy:
                        task.result(timeout=10)
                    assert busy.value.sqlite_errorcode == sqlite3.SQLITE_BUSY
                else:
                    task.result(timeout=10)
            return base_path, code_path, ident

        monkeypatch.setattr(current_store, "publish_rust_store", pressure)
        path, identity = publisher._prepare_snapshot(
            project, release_core, observed=False, lease=lease if pinned else None
        )
        if pinned:
            with open_snapshot(path, identity):
                assert query(path, root, "verify", {}, current=identity)["exit_code"] != 0
        else:
            assert not path.exists()
            with pytest.raises(sqlite3.OperationalError):
                with open_snapshot(path, identity):
                    pass


@pytest.mark.parametrize("observed_break", [False, True])
def test_explorer_keeps_a_proven_failure_an_independent_hold_and_a_disjoint_rule(
    release_core: Path, tmp_path: Path, observed_break: bool
) -> None:
    """A proven failure cannot erase an unrelated source gap or a disjoint PASS."""
    with case_root(HONEST) as root:
        source_with_gap = root / "src/b/t.ts"
        source_with_gap.write_text('import "./missing";\n' + source_with_gap.read_text())
        contract_path = root / ".archkeel.json"
        contract = json.loads(contract_path.read_text())
        contract["rules"].append(
            {
                "id": "B-NO-A",
                "kind": "forbidden_dependency",
                "source": "app.src.b",
                "target": "app.src.a",
                "include_type_checking": True,
                "rationale": "Keep these components separate.",
                "provenance": ["README.md"],
                "decided_by": "architect",
            }
        )
        for rule_id, source, limit in (
            ("FILE-SIZE-A", "src/a/a.ts", 1),
            ("FILE-SIZE-B", "src/b/t.ts", 500),
        ):
            contract["rules"].append(
                {
                    "id": rule_id,
                    "kind": "limit",
                    "metric": "physical_lines",
                    "unit": "file",
                    "source": {"include": [source]},
                    "max": limit,
                    "rationale": "Limit the source file length.",
                    "provenance": ["README.md"],
                    "decided_by": "architect",
                }
            )
        contract_path.write_text(json.dumps(contract))
        if observed_break:
            source = root / "src/a/a.ts"
            source.write_text(source.read_text() + "export const second = 2;\n")
        code, result = _validate(release_core, root, CONFIG)
        assert result["frame"]["status"] == ("FAIL" if observed_break else "UNKNOWN")
        assert code != 0
        scan = _view(release_core, tmp_path / "cache", root)
        verdict = scan.ask("verdict")
        assert verdict["status"] == result["frame"]["status"]
        assert bool(verdict["violations"]) is observed_break
        rows = {row["rule"]: row["status"] for row in scan.ask("rules", limit=100)["items"]}
        for rule, expected in (
            ("FILE-SIZE-A", "FAIL" if observed_break else "PASS"),
            ("B-NO-A", "UNKNOWN"),
            ("FILE-SIZE-B", "PASS"),
        ):
            assert result["frame"]["rules"][rule][1] == rows[rule] == expected
        kinds = {item["kind"] for item in scan.ask("unknowns", limit=100)["items"]}
        assert "source_resolution_gap" in kinds


@pytest.mark.parametrize("scope", ["", "exclude_test_sources = true\n"])
def test_verification_excludes_the_same_test_in_cli_and_explorer(
    release_core: Path, tmp_path: Path, scope: str
) -> None:
    with case_root(HONEST) as root:
        _honest_with_test_file(root, scope)
        code, result = _validate(release_core, root, CONFIG)
        assert result["frame"]["status"] == "PASS" and code == 0, result["frame"]["rules"]
        assert "src/b/protocol.test.ts" not in result["frame"]["coverage"][0]["selected_files"]
        view = _view(release_core, tmp_path / "cache", root).ask("verdict")
        assert view["status"] == "PASS"
        assert view["excluded_sources"] == 1
        assert (
            view["excluded_paths"]
            == result["frame"]["excluded_sources"]
            == ["src/b/protocol.test.ts"]
        )


def test_verification_refuses_a_request_to_grade_tests(release_core: Path) -> None:
    with case_root(HONEST) as root:
        _honest_with_test_file(root, "exclude_test_sources = false\n")
        code, result = _validate(release_core, root, CONFIG)
        assert code != 0 and "Verification checks production code only" in json.dumps(result)


def test_a_non_test_shadow_remains_selected_when_test_sources_are_excluded(
    release_core: Path, tmp_path: Path
) -> None:
    with case_root(HONEST) as root:
        (root / "src/b/protocol.ts").write_text('import "../a/a";\n')
        _honest_with_test_file(root, "exclude_test_sources = true\n")
        code, result = _validate(release_core, root, CONFIG)
        view = _view(release_core, tmp_path / "cache-shadow", root).ask("verdict")
        assert code == 1 and result["frame"]["rules"]["REQUIRES"][1] == "FAIL"
        assert result["frame"]["status"] == view["status"] == "FAIL"
        assert any(
            result["frame"]["locations"][site]["path"] == "src/b/protocol.ts"
            for detail in result["frame"]["details"]["REQUIRES"]
            for site in detail["evidence"]
        )
        assert view["excluded_paths"] == ["src/b/protocol.test.ts"]


def test_explorer_verdict_projection_refuses_snapshots_without_verification(
    tmp_path: Path,
    native_schema: str,
) -> None:
    snap = tmp_path / "no-verif.sqlite3"
    with sqlite3.connect(snap) as db:
        _store(db, native_schema, root=tmp_path)
    assert query(snap, tmp_path, "verdict", {})["status"] is None
    for op in ("findings", "unknowns", "rules"):
        with pytest.raises(ValueError, match="no contract verdict"):
            query(snap, tmp_path, op, {})
