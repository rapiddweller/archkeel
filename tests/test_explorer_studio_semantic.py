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
from corpus_support import commit_tree
from explorer_authoring import Editor
from explorer_support import browser
from studio_dataset import READY
from test_explorer_identity import _store

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_contract import apply_edit, read_tree
from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.publish.current_store import current_store, publish_rust_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import open_snapshot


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
    req = {"protocol": SCAN_PROTOCOL, "mode": "contract_v2", "root": str(worktree.resolve())}
    snapshot, _, _ = publish_rust_store(
        worktree.resolve(), core_binary, req, cache=tmp_path / "cache"
    )
    overview = query(snapshot, worktree.resolve(), "overview", {})
    assert overview["items"][0]["id"] == "component:my-system"
    assert overview["items"][0]["name"] == "my-system" != "ak-cut"
    assert overview["identity"]["system_id"] == "my-system"
    assert overview["identity"]["system_name"] == "my-system"


def test_system_scope_shows_top_level_containers_and_never_leaks_leaf_modules(
    tmp_path: Path,
    native_schema: str,
) -> None:
    snapshot = tmp_path / "system.sqlite3"
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,?,?,?,'{}')",
            [
                ("part:native", "native", "part", "system", ""),
                ("part:studio", "studio", "part", "system", ""),
                ("component:native-core", "native-core", "component", "part:native", ""),
                ("component:api", "api", "component", "part:studio", ""),
                *[
                    (
                        f"module:native.mod_{i}",
                        f"native.mod_{i}",
                        "module",
                        "system",
                        f"native/src/mod_{i}.rs",
                    )
                    for i in range(60)
                ],
            ],
        )
    scene = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    assert {item["id"] for item in scene["items"]} == {"part:native", "part:studio"}
    assert scene["groups"] == []
    assert all(item["kind"] != "module" for item in scene["items"])


def test_system_scope_without_parts_still_hides_unassigned_modules_when_components_exist(
    tmp_path: Path,
    native_schema: str,
) -> None:
    snapshot = tmp_path / "unified.sqlite3"
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,?,?,?,'{}')",
            [
                ("component:archkeel", "archkeel", "component", "system", ""),
                ("component:native", "native", "component", "component:archkeel", "native"),
                ("component:studio", "studio", "component", "component:archkeel", "studio/src"),
                ("module:orphan.leaf", "orphan.leaf", "module", "system", "scripts/orphan.py"),
            ],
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
    native_schema: str,
) -> None:
    snapshot = tmp_path / "discovery.sqlite3"
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,?,?,?,'{}')",
            [
                ("module:app.main", "app.main", "module", "system", "app/main.py"),
                ("module:app.db", "app.db", "module", "system", "app/db.py"),
            ],
        )
    scene = query(snapshot, tmp_path, "map", {"parent": "system", "view": "components"})
    assert {item["id"] for item in scene["items"]} == {"module:app.main", "module:app.db"}


def _verify(root: Path, binary: Path) -> Path:
    (root / "archkeel.toml").write_text(
        "[scan]\nlanguage = 'python'\nroots = ['.']\nnamespace = 'app'\n"
    )
    (root / "core/run.py").write_text("def run(): pass\n")
    (root / "web/app.py").write_text("value = 1\n")
    commit_tree(root)
    return current_store(
        ProjectRoot.of(root, None), binary, discovery=False, cache=root.parent / "cache"
    ).base_path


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
    snapshot = _verify(worktree, core_binary)
    identity = query(snapshot, worktree, "overview", {})["identity"]
    assert identity["system_id"] == identity["system_name"] == "my-system"
    revision = read_tree(worktree, core_binary)["architecture_revision"]
    assert revision and identity["contract_revision"] == revision
    child = worktree / "core/sub/.archkeel.json"
    child.write_text(child.read_text().replace("core-sub", "changed"))
    assert read_tree(worktree, core_binary)["architecture_revision"] != revision
    assert query(snapshot, worktree, "overview", {})["identity"] == identity
    with open_snapshot(snapshot) as db:
        parents = dict(db.execute("SELECT id, parent FROM element WHERE kind = 'component'"))
    assert parents == {
        "component:core": "system",
        "component:web": "system",
        "component:core-sub": "component:core",
    }


def test_requires_preserves_granted_operations_and_type_bindings_in_relations_query(
    tmp_path: Path,
    native_schema: str,
) -> None:
    snapshot = tmp_path / "split.sqlite3"
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, kind="target", root=tmp_path, revision="a" * 64)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:collect", "collect"), ("component:facts", "facts")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('req','component:collect','component:facts','requires','declared',?)",
            (
                json.dumps(
                    {
                        "rationale": "Read digests.",
                        "through": ["facts:sha256_hex"],
                        "granted_operations": ["public.sha256_hex"],
                        "type_bindings": ["facts:Envelope", "facts:Status"],
                    }
                ),
            ),
        )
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
    snapshot = _verify(worktree, core_binary)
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
    snapshot = _verify(worktree, core_binary)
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
