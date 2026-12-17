# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify P2 Studio semantic design, system identity, progressive disclosure, and revision sync."""

import http.client
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Thread

import pytest
from explorer_authoring import Editor
from explorer_support import browser
from studio_dataset import READY

from archkeel.exchange.core_contract import apply_edit, read_tree
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.publish import target as core_target
from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.finding import VerdictRows


def _make_contract_tree(root: Path) -> None:
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "my-system",
                "responsibilities": ["Own the platform."],
            }
        ),
        encoding="utf-8",
    )
    (root / "core").mkdir()
    (root / "core" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core",
                "responsibilities": ["Execute core logic."],
                "layer": "service",
                "provides": [
                    {
                        "id": "core-api",
                        "operations": [{"name": "run", "binding": "core:run"}],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "web").mkdir()
    (root / "web" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "web",
                "responsibilities": ["Serve browser UI."],
                "requires": [
                    {
                        "component": "core",
                        "rationale": "Invoke core execution.",
                        "through": ["core-api.run"],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )


def test_system_identity_uses_contract_id_not_worktree_folder_name(
    tmp_path: Path, core_binary: Path
) -> None:
    worktree = tmp_path / "ak-cut"
    worktree.mkdir()
    _make_contract_tree(worktree)
    contract = core_target.read_contract(worktree.resolve(), core_binary)
    root_comp = next(item for item in contract.components if item["path"] == "")
    assert root_comp["id"] == "my-system"
    assert root_comp["name"] == "my-system"
    assert root_comp["name"] != "ak-cut"

    snapshot = tmp_path / "target.sqlite3"
    identity = SnapshotIdentity(contract.revision.digest, "policy", "target")
    core_target.publish_target(snapshot, worktree.resolve(), identity, contract)
    overview = query(snapshot, worktree.resolve(), "overview", {})
    assert overview["identity"]["system_id"] == "my-system"
    assert overview["identity"]["system_name"] == "my-system"


def test_system_scope_shows_top_level_containers_and_never_leaks_leaf_modules(
    tmp_path: Path,
) -> None:
    modules = [
        {"name": f"native.mod_{i}", "component": None, "path": f"native/src/mod_{i}.rs"}
        for i in range(60)
    ]
    topology = {
        "version": 1,
        "system_parts": [{"id": "native", "title": "native"}, {"id": "studio", "title": "studio"}],
        "components": [
            {"id": "native-core", "name": "native-core", "parent": None, "part": "native"},
            {"id": "api", "name": "api", "parent": None, "part": "studio"},
        ],
        "modules": modules,
        "edges": [],
    }
    snapshot = tmp_path / "system.sqlite3"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "policy", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    scene = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    assert {item["id"] for item in scene["items"]} == {"part:native", "part:studio"}
    assert scene["groups"] == []
    assert all(item["kind"] != "module" for item in scene["items"])


def test_system_scope_without_parts_still_hides_unassigned_modules_when_components_exist(
    tmp_path: Path,
) -> None:
    topology = {
        "version": 1,
        "components": [
            {"id": "archkeel", "name": "archkeel", "parent": None, "path": ""},
            {"id": "native", "name": "native", "parent": "archkeel", "path": "native"},
            {"id": "studio", "name": "studio", "parent": "archkeel", "path": "studio/src"},
        ],
        "modules": [
            {"name": "orphan.leaf", "component": None, "path": "scripts/orphan.py"},
        ],
        "edges": [],
    }
    snapshot = tmp_path / "unified.sqlite3"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "policy", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    root_scene = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    assert [item["id"] for item in root_scene["items"]] == ["component:archkeel"]
    assert root_scene["groups"] == []
    containers = query(
        snapshot, tmp_path, "map", {"parent": "component:archkeel", "view": "contents"}
    )
    assert {item["id"] for item in containers["items"]} == {
        "component:native",
        "component:studio",
    }


def test_discovery_without_components_still_displays_modules_at_system_scope(
    tmp_path: Path,
) -> None:
    topology = {
        "version": 1,
        "components": [],
        "modules": [
            {"name": "app.main", "component": None, "path": "app/main.py"},
            {"name": "app.db", "component": None, "path": "app/db.py"},
        ],
        "edges": [],
    }
    snapshot = tmp_path / "discovery.sqlite3"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "policy", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    scene = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    assert {item["id"] for item in scene["items"]} == {"module:app.main", "module:app.db"}


def test_verification_enrichment_restores_contract_hierarchy_and_root_name(
    tmp_path: Path, core_binary: Path
) -> None:
    worktree = tmp_path / "ak-cut"
    worktree.mkdir()
    _make_contract_tree(worktree)
    (worktree / "core" / "sub").mkdir()
    (worktree / "core" / "sub" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core-sub",
                "responsibilities": ["Child component under core."],
            }
        ),
        encoding="utf-8",
    )
    topology: dict[str, object] = {
        "version": 1,
        "components": [
            {"id": "my-system", "name": "ak-cut", "parent": None},
            {"id": "core", "name": "core", "parent": None},
            {"id": "core-sub", "name": "core-sub", "parent": None},
            {"id": "web", "name": "web", "parent": None},
        ],
        "modules": [],
        "edges": [],
        "requires": [],
    }
    topology["contract_revision"] = "a" * 64
    before = json.dumps(topology)
    core_target.enrich_topology_from_contract(topology, worktree, core_binary)
    assert json.dumps(topology) == before
    topology["contract_revision"] = core_target.read_contract(worktree, core_binary).revision.digest
    core_target.enrich_topology_from_contract(topology, worktree, core_binary)
    assert topology["system_identity"] == {"id": "my-system", "name": "my-system"}
    by_id = {row["id"]: row for row in topology["components"]}  # type: ignore[union-attr]
    assert set(by_id) == {"core", "core-sub", "web"}
    assert by_id["core"]["parent"] is None
    assert by_id["web"]["parent"] is None
    assert by_id["core-sub"]["parent"] == "core"


def test_requires_preserves_granted_operations_and_type_bindings_in_relations_query(
    tmp_path: Path,
) -> None:
    topology = {
        "version": 1,
        "components": [
            {"id": "collect", "name": "collect", "parent": None},
            {"id": "facts", "name": "facts", "parent": None},
        ],
        "modules": [],
        "edges": [],
        "requires": [
            {
                "source": "collect",
                "target": "facts",
                "rationale": "Read digests.",
                "through": ["facts:sha256_hex"],
                "granted_operations": ["public.sha256_hex"],
                "type_bindings": ["facts:Envelope", "facts:Status"],
            }
        ],
    }
    snapshot = tmp_path / "split.sqlite3"

    def build(db: sqlite3.Connection) -> None:
        populate(
            db,
            topology,
            tmp_path,
            contract_revision=ContractRevision("a" * 64, {".archkeel.json": "b" * 64}),
        )

    publish_snapshot(snapshot, SnapshotIdentity("rev", "policy", "target"), build, "not collected")
    relations = query(
        snapshot, tmp_path, "relations", {"element": "component:collect", "kind": "requires"}
    )
    assert len(relations["items"]) == 1
    edge = relations["items"][0]
    assert edge["granted_operations"] == ["public.sha256_hex"]
    assert edge["type_bindings"] == ["facts:Envelope", "facts:Status"]


def test_contract_revision_endpoint_detects_external_edits_without_rescan(
    tmp_path: Path, core_binary: Path
) -> None:
    worktree = tmp_path / "repo"
    worktree.mkdir()
    _make_contract_tree(worktree)
    snapshot = tmp_path / "verified.sqlite3"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "policy", "tree"),
        lambda db: populate(
            db, {"version": 1, "components": [], "modules": [], "edges": []}, worktree
        ),
        "complete",
    )
    server = core_explorer_http._ExplorerServer(snapshot, worktree, 0, core=lambda: core_binary)
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        conn = http.client.HTTPConnection("127.0.0.1", server.server_port, timeout=10)
        conn.request("GET", "/api/v1/contract/revision")
        resp = conn.getresponse()
        assert resp.status == 200
        before = json.loads(resp.read())
        assert before["authorized"] is False
        assert isinstance(before["revision"], str) and before["revision"]
        tree_before = read_tree(worktree.resolve(), core_binary)
        assert before["revision"] == tree_before["revision"]

        edit_res = apply_edit(
            worktree.resolve(),
            core_binary,
            before["revision"],
            {"op": "add_responsibility", "component": "core", "text": "Stay deterministic."},
        )
        assert edit_res.applied

        conn.request("GET", "/api/v1/contract/revision")
        resp2 = conn.getresponse()
        assert resp2.status == 200
        after = json.loads(resp2.read())
        assert after["revision"] != before["revision"]
        assert after["revision"] == edit_res.revision
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_browser_design_in_verification_visual_authoring_revision_sync_and_theme(
    tmp_path: Path, core_binary: Path
) -> None:
    worktree = tmp_path / "ak-cut"
    worktree.mkdir()
    _make_contract_tree(worktree)
    topology: dict[str, object] = {
        "version": 1,
        "components": [
            {"id": "my-system", "name": "ak-cut", "parent": None},
            {"id": "core", "name": "core", "parent": None},
            {"id": "web", "name": "web", "parent": None},
        ],
        "modules": [
            {"name": "core.run", "component": "core", "path": "core/run.py"},
            {"name": "web.app", "component": "web", "path": "web/app.py"},
        ],
        "edges": [],
        "requires": [],
    }
    topology["contract_revision"] = core_target.read_contract(worktree, core_binary).revision.digest
    core_target.enrich_topology_from_contract(topology, worktree, core_binary)
    snapshot = tmp_path / "verified.sqlite3"
    verdict = VerdictRows("PASS", 0, 0, 0, "c" * 64, {}, (), (), {})
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "policy", "tree"),
        lambda db: populate(db, topology, worktree, verdict),
        "complete",
    )
    rescan_calls = 0

    def forbid_rescan() -> tuple[Path, list[object]]:
        nonlocal rescan_calls
        rescan_calls += 1
        return snapshot, []

    server = core_explorer_http._ExplorerServer(snapshot, worktree, 0, core=lambda: core_binary)
    server.set_rescan(forbid_rescan, [])  # type: ignore[arg-type]
    with server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=1440, height=900) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                # Explore starts active, shows contract root identity (not `ak-cut`).
                assert (
                    page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"
                )
                assert page.evaluate("document.getElementById('mode-design').disabled") is False
                assert page.evaluate(
                    "document.querySelector('a[aria-label=\"React Flow attribution\"]') === null"
                )
                assert (
                    page.evaluate("document.querySelector('.studio-project').innerText") == "ak-cut"
                )
                tree = page.evaluate("document.getElementById('architecture-tree').innerText")
                assert "my-system" in tree and "ak-cut" not in tree

                # Light theme switches whiteboard canvas to a light background.
                page.evaluate("document.querySelector('#studio-more summary').click()")
                page.wait("document.getElementById('theme')?.checkVisibility()", 10)
                page.evaluate("document.getElementById('theme').click()")
                wb_bg = page.evaluate(
                    "getComputedStyle(document.querySelector('.ak-wb')).backgroundColor"
                )
                assert wb_bg != "rgb(16, 25, 35)"

                # Switch to Design mode inside Verification without triggering any source rescan.
                page.evaluate("document.getElementById('mode-design').click()")
                page.wait(
                    f"{READY} && document.getElementById('design-tool-add-component') !== null", 30
                )
                assert rescan_calls == 0
                assert page.evaluate(
                    "document.querySelector('a[aria-label=\"React Flow attribution\"]') === null"
                )

                editor = Editor(page)
                web = """document.querySelector('[data-id="component-card:component:web"]')"""
                page.wait(f"{web} !== null", 15)
                page.evaluate(f"{web}.click()")
                editor.press("design-tool-add-component")
                editor.fill("design-add-id", "billing")
                assert page.evaluate("document.getElementById('design-add-dir').value") == (
                    "web/billing"
                )
                editor.fill("design-add-dir", "src/billing")
                editor.fill("design-add-resp", "Manage billing.")
                editor.press("design-add-submit")
                page.wait(
                    "document.getElementById('changes-pending')"
                    "?.textContent.includes('Add component billing')",
                    10,
                )
                assert "src/billing" in editor.text("design-pending-components")
                assert not (worktree / "src/billing/.archkeel.json").exists()
                editor.tab("edit")
                card = "document.querySelector('#design-pending-components button')"
                assert page.evaluate(f"getComputedStyle({card}).borderStyle") == "dashed"
                page.evaluate(f"{card}.click()")
                page.wait("document.getElementById('studio-tab-changes').ariaSelected === 'true'")

                # Both the loaded Contract and unsaved edits can reserve an ID or a path.
                editor.press("design-tool-add-component")
                for field, names in (("id", ["core", "billing"]), ("dir", ["web", "src/billing"])):
                    for name in names:
                        editor.fill(f"design-add-{field}", name)
                        assert page.evaluate(
                            "document.getElementById('design-add-submit').disabled"
                        )
                        assert name in editor.text(f"design-add-{field}-error")
                    editor.fill(f"design-add-{field}", "catalog")

                editor.fill("design-add-layer", "service")
                editor.press("design-add-planned")
                editor.press("design-add-submit")
                preview = editor.text("design-pending-components")
                assert all(word in preview for word in ("catalog", "service", "planned"))
                rows = "document.querySelectorAll('#changes-pending li')"
                assert page.evaluate(f"{rows}.length") == 4
                page.evaluate(f"{rows}[1].querySelector('button').click()")
                assert page.evaluate(f"{rows}.length") == 1
                assert "catalog" not in editor.text("design-pending-components")
                assert "billing" in editor.text("design-pending-components")

                # Stage `Connect` two-click (`web` -> `core`) from the Design toolbar.
                page.wait(
                    "document.querySelector('[data-id=\"component-card:component:web\"]') !== null",
                    15,
                )
                page.evaluate("document.getElementById('design-tool-connect').click()")
                page.wait("document.getElementById('design-connect-banner') !== null", 10)
                page.evaluate(
                    "document.querySelector('[data-id=\"component-card:component:web\"]').click()"
                )
                page.wait(
                    "document.getElementById('design-connect-banner')"
                    "?.textContent.includes('select provider for web')",
                    10,
                )
                page.evaluate(
                    """document.querySelector('[data-id="component-card:component:core"]').click()"""
                )
                page.wait("document.getElementById('design-connect-form') !== null", 10)
                page.evaluate(
                    """(() => {
                      const el = document.getElementById('design-connect-rationale');
                      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(
                        el, 'Call core api.'
                      );
                      el.dispatchEvent(new Event('input', { bubbles: true }));
                      document.getElementById('design-connect-submit').click();
                    })()"""
                )
                page.wait(
                    "document.querySelectorAll('#changes-pending li').length === 2",
                    10,
                )

                # External MCP edit triggers revision banner without discarding pending edits.
                rev = read_tree(worktree.resolve(), core_binary)["revision"]
                res = apply_edit(
                    worktree.resolve(),
                    core_binary,
                    rev,
                    {"op": "add_responsibility", "component": "core", "text": "Edited externally."},
                )
                assert res.applied
                page.wait("document.getElementById('studio-revision-banner') !== null", 15)
                assert page.evaluate("document.querySelectorAll('#changes-pending li').length") == 2
                page.evaluate("document.getElementById('studio-reload-contract').click()")
                page.wait("document.getElementById('review-accept') !== null", 15)
                assert "Edited externally." in page.evaluate(
                    "document.querySelector('.design-review').innerText"
                )
                page.evaluate("document.getElementById('review-accept').click()")
                page.wait("document.getElementById('studio-revision-banner') === null", 15)
                assert rescan_calls == 0
                assert page.evaluate("document.querySelectorAll('#changes-pending li').length") == 2
        finally:
            server.shutdown()
            running.result(timeout=5)
