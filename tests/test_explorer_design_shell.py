# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Studio's read-only design projection and contract export."""

import subprocess
from pathlib import Path

import pytest
from studio_dataset import READY, as_target, open_studio, publish, studio, topology

from archkeel.cli import core_explorer_http

ROOT = Path(__file__).resolve().parents[1]


def test_design_shell_uses_only_published_records() -> None:
    probe = """
import assert from "node:assert/strict";
import { buildTree } from "./src/archkeel/cli/assets/workspace/architecture-tree.js";
import {
  modeFor, modeRefusal, viewOwner,
} from "./src/archkeel/cli/assets/workspace/design-navigation.js";
import { contractExport, scopeFromPublished }
  from "./src/archkeel/cli/assets/design-interface/design-scope.js";

const item = (id, parent, fields = {}) => ({ id, parent, name: id, kind: "component", ...fields });
const system = item("system", null, { kind: "system" });
const root = item("component:system", system.id, { path: "" });
const core = item("component:core", root.id);
const model = item("component:model", core.id, { public: ["read"] });
const leaf = item("leaf", model.id);
const other = item("other", root.id);
const tree = buildTree(system, [[root, core], [model, leaf, other]]);
assert.equal(tree.root, root);
assert.deepEqual(tree.children.get(core.id), [model]);
assert.deepEqual(tree.chain(leaf.id), [root, core, model, leaf]);
assert.throws(() => buildTree(system, [[model]]), /parent/);
assert.throws(() => buildTree(system, [[root, root]]), /repeats/);
assert.throws(() => buildTree(system, [[item("a", "b"), item("b", "a")]]), /cycle/);

assert.equal(modeFor("target"), "design");
assert.equal(modeFor("discovery"), "explore");
assert.equal(modeFor("verification"), "explore");
assert.match(modeRefusal("explore", "target"), /No measured scan/);
assert.match(modeRefusal("design", "verification"), /--target/);
assert.equal(modeRefusal("design", "target"), null);
assert.equal(viewOwner("system", tree, model, leaf), root);
assert.equal(viewOwner("components", tree, root, leaf), core);
assert.equal(viewOwner("internal", tree, root, model), model);
assert.equal(viewOwner("interface", tree, root, leaf), null);
assert.equal(viewOwner("interface", tree, root, model), model);

const requires = (id, source, target, extra = {}) => ({
  id, source, target, kind: "requires", resolution: "declared", ...extra,
});
const first = requires("first", model.id, other.id, {
  through: ["read"], rationale: "Read a record.",
});
const second = requires("second", other.id, model.id);
const missing = requires("missing", model.id, "unpublished");
const noTarget = requires("no-target", model.id, null);
const raw = { id: "system", public: [], scan: null };
const contracts = new Map([
  [root.id, { path: ".archkeel.json", node: raw }],
  [core.id, { path: "core/.archkeel.json", node: { id: "core" } }],
]);
const result = scopeFromPublished("components", core, [model], tree.items, [
  first, second, first, missing, noTarget,
], contracts);
assert.deepEqual(result.scope.members, [model]);
assert.deepEqual(result.scope.context, [other]);
assert.deepEqual(result.scope.dependencies.map(dep => dep.edge.id), ["first", "second"]);
assert.equal(result.scope.dependencies[0].source, model);
assert.equal(result.scope.dependencies[0].target, other);
assert.equal(result.scope.dependencies[0].through, first.through);
assert.equal(result.scope.dependencies[0].rationale, first.rationale);
assert.equal(result.scope.dependencies[0].edge.scope_class, "boundary");
assert.equal(result.dropped, 2);
assert.equal(result.scope.contracts, contracts);
const provider = scopeFromPublished("interface", model, [model], tree.items, [first], contracts);
assert.equal(provider.scope.provider, model);
assert.equal(provider.scope.dependencies[0].edge.target, other.id);

assert.deepEqual(JSON.parse(contractExport(contracts, [root, core])), {
  ".archkeel.json": raw, "core/.archkeel.json": { id: "core" },
});
assert.equal(contractExport(contracts, [root, model]), null);
assert.equal(contractExport(contracts, []), null);
assert.equal(contractExport(new Map([
  [root.id, { path: "same", node: raw }], [core.id, { path: "same", node: raw }],
]), [root, core]), null);
"""
    subprocess.run(["node", "--input-type=module", "-e", probe], check=True, cwd=ROOT)


def test_target_tree_keyboard_and_tabs_keep_the_newest_scope(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    data = topology([], 0, part=False)
    data["components"] = [
        {"id": "core", "parent": None, "name": "core", "public": []},
        {"id": "model", "parent": "core", "name": "model", "public": ["read"]},
        {"id": "leaf", "parent": "model", "name": "leaf", "public": []},
    ]
    snapshot = publish(tmp_path, data)
    monkeypatch.setattr(core_explorer_http, "query", as_target("12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const original = window.fetch;
              window.fetch = async (...args) => {
                const url = new URL(args[0], location.href);
                const response = await original(...args);
                if (url.pathname === '/api/v1/relations' &&
                    url.searchParams.get('element') === 'component:model' && window.holdModel) {
                  await new Promise(resolve => { window.releaseModel = resolve; });
                }
                return response;
              };
            }""",
        )
        open_studio(page, url)
        views = "document.querySelectorAll('[aria-label=\"UML diagrams\"] button')"
        tree = "document.querySelectorAll('[role=treeitem]')"
        page.evaluate(f"{tree}[0].focus()")
        page.press("ArrowDown")
        page.press("ArrowDown")
        assert page.evaluate("document.activeElement.dataset.componentId") == "component:model"
        page.press(" ")
        assert page.evaluate(f"{tree}[2].ariaSelected") == "true"
        page.evaluate(f"{views}[3].click()")
        page.wait(f"{READY} && {views}[3].ariaPressed === 'true'")
        breadcrumb = "document.getElementById('scope-breadcrumbs').textContent"
        assert page.evaluate(breadcrumb) == "System/Core/Model/Model interface"
        assert (
            page.evaluate("document.getElementById('studio-tab-inspector').ariaSelected") == "true"
        )
        page.evaluate("document.getElementById('studio-tab-contract').click()")
        assert (
            page.evaluate("document.getElementById('studio-tab-contract').ariaSelected") == "true"
        )

        page.evaluate(f"{views}[0].click()")
        page.wait(f"{READY} && {views}[0].ariaPressed === 'true'")
        page.evaluate(f"window.holdModel = true; {tree}[2].click()")
        page.wait(f"!{views}[3].disabled")
        page.evaluate(f"{views}[3].click()")
        page.wait("typeof window.releaseModel === 'function'")
        page.evaluate(f"{views}[0].click()")
        page.wait(f"{READY} && {views}[0].ariaPressed === 'true'")
        page.evaluate("window.releaseModel()")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate(breadcrumb) == "System"
        assert page.evaluate(f"{views}[0].ariaPressed") == "true"
        export = "document.querySelector('.studio-export')"
        page.wait(f"{export}.title === 'The artifact does not publish a complete contract tree.'")
        assert page.evaluate(f"{export}.disabled")
