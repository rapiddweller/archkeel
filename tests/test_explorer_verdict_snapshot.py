# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer snapshots, integrity and source scope."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path

import pytest
from core_support import HONEST, case_root, run
from corpus_support import Case, materialized
from shop_system import SHOP_PART, shop_alone
from test_explorer_verdict import ENTITIES, SHOP, _honest_with_test_file, _plants, _validate, _view

from archkeel import explorer_mcp
from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_explorer_identity import current_identity
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    cache_path,
    open_snapshot,
    publish_snapshot,
)
from archkeel.explorer_queries import query

CONFIG = "archkeel.toml"  # the config of the honest corpus project


@pytest.mark.usefixtures("studio_assets")
@pytest.mark.usefixtures("typescript_compiler")
def test_mutated_snapshot_never_verifies_and_explore_scans_again(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("shop", SHOP, files=_plants())) as root:
        project = ProjectRoot.of(shop_alone(root), SHOP_PART)
        scans = []

        def scan(target: ProjectRoot):
            scans.append(True)
            return core_only._exchange_scan(
                Options(config=target.config, topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        path, identity = core_explorer._prepare_snapshot(
            project, release_core, scan, observed=False
        )
        current = current_identity(project, release_core)
        assert current == identity
        assert query(path, root, "verdict", {}, current=current)["status"] == "FAIL"
        with sqlite3.connect(path) as db:
            db.execute("UPDATE verdict SET status='PASS',exit_code=0")

        tampered = query(path, root, "verify", {}, current=current)
        assert tampered["exit_code"] != 0
        assert tampered["verdict"]["status"] == "PASS"
        assert tampered["verdict"]["freshness"] == "fresh"
        source = root / ENTITIES
        original = source.read_text()
        source.write_text(original + "\n# change the source\n")
        changed = current_identity(project, release_core)
        stale = query(path, root, "verify", {}, current=changed)
        assert stale["exit_code"] != 0 and stale["verdict"]["freshness"] == "stale"
        source.write_text(original)

        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), path, root, lambda: current)
        assert registered["verify"]()["exit_code"] != 0
        with _ExplorerServer(path, root, 0, fingerprint=lambda: current) as server:
            with ThreadPoolExecutor() as pool:
                running = pool.submit(server.serve_forever)
                try:
                    client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                    client.request("GET", "/api/verify")
                    assert json.loads(client.getresponse().read())["exit_code"] != 0
                finally:
                    server.shutdown()
                    running.result(timeout=3)

        with open_snapshot(path, identity), open_snapshot(path, identity):
            with ThreadPoolExecutor() as pool:
                running = pool.submit(
                    core_explorer._prepare_snapshot, project, release_core, scan, observed=False
                )
                again, _ = running.result(timeout=10)
            assert query(path, root, "verdict", {}, current=current)["status"] == "PASS"
        assert again != path and len(scans) == 2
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
@pytest.mark.usefixtures("typescript_compiler")
def test_snapshot_handoff_under_budget_pressure(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, pinned: bool
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("shop", SHOP, files=_plants())) as root, ExitStack() as lease:
        project = ProjectRoot.of(shop_alone(root), SHOP_PART)
        original = core_explorer._publish

        def pressure(path, *args, **kwargs):
            original(path, *args, **kwargs)
            cache = path.parent.parent
            limit = sum(file.stat().st_size for file in cache.rglob("*") if file.is_file())
            identity = SnapshotIdentity("other", "other", "other")
            other = cache_path(cache, tmp_path / "other", identity)

            def populate(db):
                db.execute("CREATE TABLE example(value TEXT)")

            with ThreadPoolExecutor() as pool:
                task = pool.submit(
                    publish_snapshot, other, identity, populate, "complete", max_bytes=limit
                )
                if pinned:
                    with pytest.raises((ValueError, sqlite3.OperationalError)):
                        task.result(timeout=10)
                else:
                    task.result(timeout=10)

        monkeypatch.setattr(core_explorer, "_publish", pressure)

        def scan(target: ProjectRoot):
            return core_only._exchange_scan(
                Options(config=target.config, topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        path, identity = core_explorer._prepare_snapshot(
            project, release_core, scan, observed=False, lease=lease if pinned else None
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
@pytest.mark.usefixtures("typescript_compiler")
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
        for rule_id, source, max_lines in (
            ("FILE-SIZE-A", "src/a/a.ts", 1),
            ("FILE-SIZE-B", "src/b/t.ts", 500),
        ):
            contract["rules"].append(
                {
                    "id": rule_id,
                    "kind": "file_size",
                    "source": {"include": [source]},
                    "max_lines": max_lines,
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


@pytest.mark.usefixtures("typescript_compiler")
def test_an_implicit_scope_includes_the_test_source_in_both_runs(
    release_core: Path, tmp_path: Path
) -> None:
    """A test-named file is selected unless the config excludes it."""
    with case_root(HONEST) as root:
        _honest_with_test_file(root)
        code, result = _validate(release_core, root, CONFIG)
        assert result["frame"]["status"] == "FAIL" and code != 0, result["frame"]["rules"]
        assert "src/b/protocol.test.ts" in result["frame"]["coverage"][0]["selected_files"]
        view = _view(release_core, tmp_path / "cache", root).ask("verdict")
        assert view["status"] == "FAIL"
        assert view["excluded_sources"] == 0 and view["excluded_paths"] == []


@pytest.mark.usefixtures("typescript_compiler")
def test_a_stated_test_scope_gives_the_view_the_ruling_of_validate(
    release_core: Path, tmp_path: Path
) -> None:
    for scope, expected, excluded in (
        ("exclude_test_sources = false\n", "FAIL", []),
        ("exclude_test_sources = true\n", "PASS", ["src/b/protocol.test.ts"]),
    ):
        with case_root(HONEST) as root:
            _honest_with_test_file(root, scope)
            _, result = _validate(release_core, root, CONFIG)
            view = _view(release_core, tmp_path / f"cache-{expected}", root).ask("verdict")
            assert result["frame"]["status"] == view["status"] == expected
            assert result["frame"].get("excluded_sources", []) == excluded
            selected = result["frame"]["coverage"][0]["selected_files"]
            assert ("src/b/protocol.test.ts" in selected) == (not excluded)
            assert view["excluded_paths"] == excluded
            assert view["excluded_sources"] == len(excluded)


@pytest.mark.usefixtures("typescript_compiler")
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


def test_explorer_verdict_projection_refuses_legacy_frames_without_verification() -> None:
    from archkeel.cli.core_evidence import ViolationDetail
    from archkeel.cli.core_explorer_verdict import _canonical_findings, _undecided_rules
    from archkeel.cli.core_frame import CoreError, CoreFrame, Status, _RuleVerdict
    from archkeel.cli.core_topology import Component, Topology

    topology = Topology(
        True,
        False,
        (),
        {},
        (Component("a", "a", None, (), False, None, (), (), (), ()),),
        (),
        (),
        (),
        (),
        (),
    )
    detail = ViolationDetail("a", "b", "legacy", (), None, None, False, None, None)
    frame = CoreFrame(
        {},
        "core",
        Status.FAIL,
        "complete",
        {"R": _RuleVerdict("forbidden_dependency", Status.UNKNOWN)},
        {"R": 1},
        {"R": "missing"},
        {},
        (),
        (),
        details={"R": (detail,)},
        topology=topology,
    )
    with pytest.raises(CoreError, match=r"verification\.findings"):
        _canonical_findings(frame, {})
    with pytest.raises(CoreError, match=r"verification\.unknown"):
        _undecided_rules({})
