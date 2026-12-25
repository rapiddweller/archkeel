# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic parity and Studio HTTP request-count tests."""

from __future__ import annotations

import json
import shutil
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

import pytest
from corpus_support import commit_tree
from explorer_support import browser
from studio_dataset import READY
from test_explorer_identity_freshness import (
    _init_repo,
    _mcp_tools,
    _probe_snapshot,
)

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query import projections as explorer_projections
from archkeel.explorer.snapshot.store import (
    open_snapshot,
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
            path, identity = publisher._prepare_snapshot(
                project, binary, observed=discovery, system=system, lease=lease
            )
            with open_snapshot(path, identity) as db:
                context = read_snapshot_context(db)
                assert context is not None
                assert context.identity == identity
                assert (context.config_path, context.discovery, context.system_mode) == (
                    config,
                    discovery,
                    system,
                )

            studio_probe = _probe_snapshot(path, root, binary)
            mcp_probe = _probe_snapshot(path, root, binary, config=None)
            mcp_same_cfg = _probe_snapshot(path, root, binary, config=config)
            assert studio_probe is not None and studio_probe[0] == identity
            assert mcp_probe is not None and mcp_probe[0] == identity
            assert mcp_same_cfg is not None and mcp_same_cfg[0] == identity

            tools = _mcp_tools(
                path,
                root,
                lambda p=path: _probe_snapshot(p, root, binary),
            )
            reply = tools["verification"]()
            assert reply["freshness"] == "fresh"
            assert reply["kind"] == ("discovery" if discovery else "current")

            # Conflicting explicit --config on MCP fails closed (never false FRESH).
            other_config = "archkeel.toml" if config != "archkeel.toml" else "alt/archkeel.toml"
            assert _probe_snapshot(path, root, binary, config=other_config) is None
            conflict_tools = _mcp_tools(
                path,
                root,
                lambda p=path, c=other_config: _probe_snapshot(p, root, binary, config=c),
            )
            conflict_reply = conflict_tools["verification"]()
            assert conflict_reply["freshness"] == "unknown"
            if not discovery:
                assert conflict_reply["kind"] == "historical"

    # Counter-examples: tampering stored mode/config metadata in SQLite always fails closed.
    project = ProjectRoot.of(root, "archkeel.toml")
    tamper_cases = [
        ("UPDATE snapshot_meta SET system_mode=1", "stale"),
        ("UPDATE snapshot_meta SET config_path='alt/archkeel.toml'", "stale"),
        ("UPDATE snapshot_meta SET config_path=''", "unknown"),
        ("UPDATE snapshot_meta SET system_mode=2", "unknown"),
    ]
    with ExitStack() as lease:
        base_snap, base_identity = publisher._prepare_snapshot(
            project, binary, observed=False, system=False, lease=lease
        )
        for idx, (sql, expected_freshness) in enumerate(tamper_cases):
            path = tmp_path / f"tamper-{idx}.sqlite3"
            shutil.copy2(base_snap, path)
            with sqlite3.connect(path) as db:
                db.execute(sql)
                db.commit()
            tools = _mcp_tools(
                path,
                root,
                lambda p=path: _probe_snapshot(p, root, binary),
            )
            reply = tools["verification"]()
            assert reply["freshness"] == expected_freshness, (sql, reply)
            assert reply["kind"] == "historical", (sql, reply)

    # Corrupt/blank context columns fail closed (`read_snapshot_context` -> None).
    legacy = tmp_path / "legacy.sqlite3"
    shutil.copy2(base_snap, legacy)
    with sqlite3.connect(legacy) as db:
        db.execute("UPDATE snapshot_meta SET config_path=''")
        db.commit()
    with open_snapshot(legacy, base_identity) as db:
        assert read_snapshot_context(db) is None
    assert _probe_snapshot(legacy, root, binary) is None


@pytest.mark.usefixtures("studio_assets")
def test_studio_http_request_counts_and_verification_projection_cache(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Verify Studio HTTP request counts and 0 full-frame re-parses on verification pagination."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)

    frame_loads = 0
    real_load = explorer_projections._load_verification_projection

    def spy_load(db: sqlite3.Connection) -> Any:
        nonlocal frame_loads
        frame_loads += 1
        return real_load(db)

    monkeypatch.setattr(explorer_projections, "_load_verification_projection", spy_load)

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

    (root / "archkeel.toml").write_text(
        "[scan]\nlanguage = 'python'\nroots = ['src']\nnamespace = 'src'\n", encoding="utf-8"
    )
    (root / "README.md").write_text("# Doc\n", encoding="utf-8")
    (root / "src" / "comp_a").mkdir(parents=True)
    (root / "src" / "comp_b").mkdir(parents=True)
    (root / "src" / "a.py").unlink(missing_ok=True)
    (root / "src" / "b.py").unlink(missing_ok=True)
    (root / "src" / "comp_a" / "a.py").write_text(
        "\n".join(f"import src.comp_b.b{i}" for i in range(60)) + "\n",
        encoding="utf-8",
    )
    for i in range(60):
        (root / "src" / "comp_b" / f"b{i}.py").write_text(f"V = {i}\n", encoding="utf-8")
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "app",
                "responsibilities": ["Demo"],
                "rules": [
                    {
                        "id": "REQ",
                        "kind": "complete_requires",
                        "rationale": "Grant deps.",
                        "decided_by": "architect",
                        "provenance": ["README.md"],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "comp_a" / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "comp-a", "responsibilities": ["A"]}),
        encoding="utf-8",
    )
    (root / "src" / "comp_b" / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "comp-b", "responsibilities": ["B"]}),
        encoding="utf-8",
    )
    commit_tree(root)

    with ExitStack() as lease:
        path, _ = publisher._prepare_snapshot(
            project,
            binary,
            observed=False,
            lease=lease,
        )
        probe = lambda: _probe_snapshot(path, root, binary)  # noqa: E731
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
                # A verified view reads the live contract once, to compare its revision.
                contract_url = "location.origin + '/api/v1/contract'"
                page.wait(f"performance.getEntriesByName({contract_url}).length === 1", 15)
                assert count("/api/v1/contract") == 1, requests
                assert frame_loads == 1

                # Story <-> Explore toggle: +0 verification requests.
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('story').click()")
                page.wait("document.querySelector('main.studio-main')?.hidden === true", 15)
                page.evaluate("document.getElementById('mode-explore').click()")
                page.wait("document.querySelector('main.studio-main')?.hidden === false", 15)
                assert count("/api/v1/verification") == 1, requests

                # Opening the panel loads any pages needed to complete the rule list.
                with open_snapshot(path) as db:
                    rules = db.execute("SELECT COUNT(*) FROM rule_verdict").fetchone()[0]
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait("document.querySelectorAll('#verification-findings li').length > 0", 15)
                page.wait(
                    f"document.querySelectorAll('#verification-rules > li').length === {rules}", 15
                )
                pages = [
                    params for endpoint, params in requests if endpoint == "/api/v1/verification"
                ]
                assert all("cursor=" in params for params in pages[1:])
                assert len(set(pages)) == len(pages)
                for verdict_filter in ("UNKNOWN", "FAIL", ""):
                    page.evaluate(
                        "(() => { const s = document.getElementById('verification-verdict');"
                        f" s.value = {json.dumps(verdict_filter)};"
                        " s.dispatchEvent(new Event('change', { bubbles: true })); })()"
                    )
                assert count("/api/v1/verification") == len(pages), requests

                # A focus event never triggers /api/v1/contract revision polling.
                page.evaluate("window.dispatchEvent(new Event('focus'))")
                assert count("/api/v1/contract") == 1, requests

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
                    ".find(n => n.dataset.id === 'module:src.comp_a.a')"
                )
                page.wait(f"{mod_sel} !== undefined", 15)
                page.select_map_card(mod_sel)
                page.wait(
                    "document.querySelector('#selection-details h2') !== null"
                    " && !document.querySelector('#selection-details')"
                    "?.textContent.includes('Loading')",
                    15,
                )
                relations_before = count("/api/v1/relations")
                assert relations_before >= 1, requests
                assert count("/api/v1/contract") == 1

                # The tabs reuse the one Contract read; Edit never refetches it.
                page.evaluate("document.getElementById('studio-tab-edit').click()")
                page.wait(
                    "document.getElementById('ce-revision') !== null || "
                    "document.getElementById('ce-load-error') !== null",
                    15,
                )
                assert count("/api/v1/contract") == 1, requests
                page.evaluate("document.getElementById('studio-tab-changes').click()")
                page.evaluate("document.getElementById('studio-tab-inspector').click()")
                page.evaluate("document.getElementById('studio-tab-edit').click()")
                page.evaluate("document.getElementById('studio-tab-inspector').click()")
                assert count("/api/v1/relations") == relations_before, requests
                assert count("/api/v1/contract") == 1, requests
                assert count("/api/v1/verification") == len(pages), requests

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
                assert count("/api/v1/verification") == len(pages) + 1, requests
                assert frame_loads == 1, (
                    f"expected 0 frame re-parses on paginate, got {frame_loads}"
                )
            finally:
                server.shutdown()
                running.result(timeout=5)
