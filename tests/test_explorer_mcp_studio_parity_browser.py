# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic parity and Studio HTTP request-count tests."""

from __future__ import annotations

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_identity_freshness import (
    _discovery_frame,
    _init_repo,
    _mcp_tools,
    _verification_frame,
)

from archkeel import explorer_queries, explorer_verification
from archkeel.cli import core_explorer, core_explorer_http, core_explorer_identity
from archkeel.cli.core_binding import ProjectRoot
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    open_snapshot,
    publish_snapshot,
    read_snapshot_context,
)


def test_mcp_and_studio_identity_parity_and_fail_closed_counter_examples(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Studio HTTP and MCP share one identity path across modes and fail closed on tamper."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)

    modes = [
        ("archkeel.toml", False, True),  # --system
        ("archkeel.toml", True, False),  # --discovery
        ("archkeel.toml", True, True),  # --discovery --system (covers core_explorer:166 fix)
        ("alt/archkeel.toml", False, False),  # non-default --config
    ]
    with ExitStack() as lease:
        for config, discovery, system in modes:
            project = ProjectRoot.of(root, config)
            scan = (
                (lambda _p: (b"", _discovery_frame()))
                if discovery
                else (lambda _p: (b"", _verification_frame(root)))
            )
            path, identity = core_explorer._prepare_snapshot(
                project, binary, scan, observed=discovery, system=system, lease=lease
            )
            with open_snapshot(path, identity) as db:
                assert read_snapshot_context(db) == (config, discovery, system)

            # Studio HTTP and MCP invoke the exact same `snapshot_identity`.
            studio_probe = core_explorer_identity.snapshot_identity(path, root, binary)
            mcp_probe = core_explorer_identity.snapshot_identity(path, root, binary, config=None)
            mcp_same_cfg = core_explorer_identity.snapshot_identity(
                path, root, binary, config=config
            )
            assert studio_probe is not None and studio_probe[0] == identity
            assert mcp_probe == studio_probe
            assert mcp_same_cfg == studio_probe

            tools = _mcp_tools(
                path,
                root,
                lambda p=path: core_explorer_identity.snapshot_identity(p, root, binary),
            )
            reply = tools["verification"]()
            assert reply["freshness"] == "fresh"
            assert reply["kind"] == ("discovery" if discovery else "current")

            # Conflicting explicit --config on MCP fails closed (never false FRESH).
            other_config = "archkeel.toml" if config != "archkeel.toml" else "alt/archkeel.toml"
            assert (
                core_explorer_identity.snapshot_identity(path, root, binary, config=other_config)
                is None
            )
            conflict_tools = _mcp_tools(
                path,
                root,
                lambda p=path, c=other_config: core_explorer_identity.snapshot_identity(
                    p, root, binary, config=c
                ),
            )
            conflict_reply = conflict_tools["verification"]()
            assert conflict_reply["freshness"] == "unknown"
            if not discovery:
                assert conflict_reply["kind"] == "historical"

    # Counter-examples: tampering stored mode/config metadata in SQLite always fails closed.
    project = ProjectRoot.of(root, "archkeel.toml")
    tamper_cases = [
        ("UPDATE snapshot SET system=1", "stale"),
        ("UPDATE snapshot SET discovery=1", "stale"),
        ("UPDATE snapshot SET config='alt/archkeel.toml'", "stale"),
        ("UPDATE snapshot SET config=NULL", "unknown"),
        ("UPDATE snapshot SET system=2", "unknown"),
    ]
    with ExitStack() as lease:
        for sql, expected_freshness in tamper_cases:
            path, _ = core_explorer._prepare_snapshot(
                project,
                binary,
                lambda _p: (b"", _verification_frame(root)),
                observed=False,
                system=False,
                lease=lease,
            )
            with sqlite3.connect(path) as db:
                db.execute(sql)
                db.commit()
            tools = _mcp_tools(
                path,
                root,
                lambda p=path: core_explorer_identity.snapshot_identity(p, root, binary),
            )
            reply = tools["verification"]()
            assert reply["freshness"] == expected_freshness, (sql, reply)
            assert reply["kind"] == "historical", (sql, reply)

    # Backward compatibility: a legacy DB without context columns still opens and fails closed.
    legacy = tmp_path / "legacy.sqlite3"
    legacy_id = SnapshotIdentity("rev", "contract", "source")
    publish_snapshot(
        legacy,
        legacy_id,
        lambda db: explorer_queries.populate(
            db, {"version": 1, "components": [], "modules": [], "edges": []}, root
        ),
        "UNKNOWN",
    )
    with sqlite3.connect(legacy) as db:
        db.execute("DROP TABLE snapshot")
        db.execute(
            "CREATE TABLE snapshot(revision TEXT,contract TEXT,source TEXT,coverage TEXT,"
            "complete INTEGER)"
        )
        db.execute(
            "INSERT INTO snapshot VALUES (?,?,?,?,1)",
            (legacy_id.revision, legacy_id.contract, legacy_id.source, "UNKNOWN"),
        )
        db.commit()
    with open_snapshot(legacy, legacy_id) as db:
        assert read_snapshot_context(db) is None
    assert core_explorer_identity.snapshot_identity(legacy, root, binary) is None


@pytest.mark.usefixtures("studio_assets")
def test_studio_http_request_counts_and_verification_projection_cache(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Verify Studio HTTP request counts and 0 full-frame re-parses on verification pagination."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)

    frame_loads = 0
    real_load = explorer_verification._load_verification_projection

    def spy_load(db: sqlite3.Connection) -> Any:
        nonlocal frame_loads
        frame_loads += 1
        return real_load(db)

    monkeypatch.setattr(explorer_verification, "_load_verification_projection", spy_load)

    requests: list[tuple[str, str]] = []
    real_do_get = core_explorer_http._Browse.do_GET

    def spy_do_get(handler: core_explorer_http._Browse) -> None:
        parsed = urlsplit(handler.path)
        if parsed.path.startswith("/api/"):
            requests.append((parsed.path, parsed.query))
        real_do_get(handler)

    monkeypatch.setattr(core_explorer_http._Browse, "do_GET", spy_do_get)

    def count(endpoint: str) -> int:
        return sum(1 for path, _ in requests if path == endpoint)

    with ExitStack() as lease:
        path, _ = core_explorer._prepare_snapshot(
            project,
            binary,
            # 60 findings ensures page 1 (limit=50) has a next_cursor for pagination.
            lambda _p: (b"", _verification_frame(root, finding_count=60)),
            observed=False,
            lease=lease,
        )
        probe = lambda: core_explorer_identity.snapshot_identity(path, root, binary)  # noqa: E731
        server = core_explorer_http._ExplorerServer(path, root, 0, fingerprint=probe)
        with server, ThreadPoolExecutor(1) as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                # Wait until the single initial verification fetch populates summary and panel.
                page.wait(
                    "document.getElementById('verification-status')?.dataset.status === 'FAIL'",
                    30,
                )
                assert count("/api/v1/verification") == 1, requests
                assert count("/api/v1/contract") == 0, requests
                assert frame_loads == 1

                # Story <-> Explore toggle: +0 verification requests.
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('story').click()")
                page.wait("document.querySelector('main.studio-main')?.hidden === true", 15)
                page.evaluate("document.getElementById('mode-explore').click()")
                page.wait("document.querySelector('main.studio-main')?.hidden === false", 15)
                assert count("/api/v1/verification") == 1, requests

                # Open Verification panel and switch filters: +0 verification requests.
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait("document.querySelectorAll('#verification-findings li').length > 0", 15)
                for verdict_filter in ("UNKNOWN", "FAIL", ""):
                    page.evaluate(
                        "(() => { const s = document.getElementById('verification-verdict');"
                        f" s.value = {json.dumps(verdict_filter)};"
                        " s.dispatchEvent(new Event('change', { bubbles: true })); })()"
                    )
                assert count("/api/v1/verification") == 1, requests

                # Focus event before Edit/Changes never triggers /api/v1/contract revision polling.
                page.evaluate("window.dispatchEvent(new Event('focus'))")
                assert count("/api/v1/contract") == 0, requests

                # Open comp-a and select src.a so Inspector mounts <Relations> and loads relations.
                comp_sel = (
                    "[...document.querySelectorAll('.react-flow__node')]"
                    ".find(n => n.dataset.id === 'component:comp-a')"
                )
                page.wait(f"{comp_sel} !== undefined", 15)
                page.evaluate(
                    f"{comp_sel}.dispatchEvent(new MouseEvent('dblclick', {{ bubbles: true }}))"
                )
                page.wait(READY, 30)
                mod_sel = (
                    "[...document.querySelectorAll('.react-flow__node')]"
                    ".find(n => n.dataset.id === 'module:src.a')"
                )
                page.wait(f"{mod_sel} !== undefined", 15)
                page.evaluate(f"{mod_sel}.click()")
                page.wait(
                    "document.querySelector('#selection-details h2') !== null"
                    " && !document.querySelector('#selection-details')"
                    "?.textContent.includes('Loading')",
                    15,
                )
                relations_before = count("/api/v1/relations")
                assert relations_before >= 1, requests
                assert count("/api/v1/contract") == 0

                # Switching to Edit triggers deferred GET /api/v1/contract once; tabs never refetch.
                page.evaluate("""(() => {
                    const realFetch = window.fetch;
                    window.contractAttempts = 0;
                    window.fetch = (...args) => {
                      if (args[0] !== "/api/v1/contract") return realFetch(...args);
                      window.contractAttempts++;
                      return new Promise(resolve => { window.releaseContract = () => {
                        window.fetch = realFetch;
                        resolve(realFetch(...args));
                      }; });
                    };
                })()""")
                page.evaluate("document.getElementById('studio-tab-edit').click()")
                page.wait("typeof window.releaseContract === 'function'", 15)
                assert page.evaluate(
                    "document.getElementById('ce-load-error')?.textContent"
                    ".includes('Reading the Contract')"
                )
                assert count("/api/v1/contract") == 0, requests
                assert page.evaluate("window.contractAttempts") == 1
                page.evaluate("window.releaseContract()")
                page.wait(
                    "document.getElementById('ce-revision') !== null || "
                    "(document.getElementById('ce-load-error') !== null && "
                    "!document.getElementById('ce-load-error').textContent"
                    ".includes('Reading the Contract'))",
                    15,
                )
                assert count("/api/v1/contract") == 1, requests
                page.evaluate("document.getElementById('studio-tab-changes').click()")
                page.evaluate("document.getElementById('studio-tab-inspector').click()")
                page.evaluate("document.getElementById('studio-tab-edit').click()")
                page.evaluate("document.getElementById('studio-tab-inspector').click()")
                assert count("/api/v1/relations") == relations_before, requests
                assert count("/api/v1/contract") == 1, requests
                assert count("/api/v1/verification") == 1, requests

                # Paginate verification ("More rows"): +1 HTTP request, +0 full frame parses!
                before_findings = page.evaluate(
                    "document.querySelectorAll('#verification-findings li').length"
                )
                page.wait("document.getElementById('verification-more') !== null", 15)
                page.evaluate("document.getElementById('verification-more').click()")
                page.wait(
                    "document.querySelectorAll('#verification-findings li').length"
                    f" > {before_findings}",
                    15,
                )
                assert count("/api/v1/verification") == 2, requests
                assert frame_loads == 1, (
                    f"expected 0 frame re-parses on paginate, got {frame_loads}"
                )
            finally:
                server.shutdown()
                running.result(timeout=5)
