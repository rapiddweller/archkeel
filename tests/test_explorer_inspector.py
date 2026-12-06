# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Inspector presentation rules without a browser."""

import subprocess
from pathlib import Path

import pytest

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_inspector_presentation_rules() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const source = await readFile("src/archkeel/cli/assets/inspector/view-model.js", "utf8");
const {
  surface, surfaceCount, identity, unpublished, KIND_NOTE, sectionState, count, currentReply,
  mapConnections, groupConnections,
} = await import("data:text/javascript;base64," + Buffer.from(source).toString("base64"));
const item = { id: "x", name: "x", kind: "component", public_names: [
  { identity: "a:Alpha", display_name: "Alpha" },
  { identity: "b:Beta", display_name: "Beta" },
] };
assert.equal(surface(item, "ALPHA", 50).items[0].identity, "a:Alpha");
assert.equal(surface(item, "missing", 50).matches, 0);
assert.equal(surface(item, "", 1).items.length, 1);
assert.equal(surface(item, "", 1).total, 2);
assert.equal(surfaceCount(1, 2), "1 of 2");
const missing = identity({ id: "f", name: "f", kind: "method", language: "rust" });
assert.deepEqual(missing.missing, ["layer", "path", "status"]);
assert.equal(unpublished(missing.missing), "Not published: layer, path, status");
assert.equal(unpublished([]), null);
assert.equal(KIND_NOTE, "The kind of an exported symbol is not published.");
assert.equal(missing.rows.some(row => ["Layer", "Path", "Status"].includes(row.label)), false);
const published = identity({ id: "f", name: "f", kind: "method", layer: "core", path: "f.rs",
  is_planned: true, module_count: null });
assert.deepEqual(published.missing, ["language"]);
assert.equal(published.rows.find(row => row.label === "Modules").value,
  "not measured: Target has no source verification");
assert.equal(published.rows.find(row => row.label === "Status").value, "planned");
const state = { loaded: true, loading: false, failed: false, count: 0,
  hasMore: false, complete: true, reason: null };
assert.equal(sectionState({ ...state, loaded: false }).label, "Not loaded");
assert.equal(sectionState(state).label, "None (confirmed)");
assert.equal(sectionState({ ...state, count: 1 }).label, "Available");
assert.equal(sectionState({ ...state, complete: false }).label, "Unknown");
assert.equal(sectionState({ ...state, count: null }).label, "Unknown");
assert.equal(sectionState({ ...state, hasMore: true }).label, "Unknown");
assert.equal(sectionState({ ...state, failed: true }).label, "Unknown");
const reason = "Rust call resolution covers direct calls to local functions only.";
assert.equal(sectionState({ ...state, reason }).label, "Unknown");
assert.equal(count(null), "not measured: Target has no source verification");
assert.equal(count(0), "0");
assert.equal(currentReply(1, 2), false);
assert.equal(currentReply(2, 2), true);
const edge = { kind: "import", resolution: "resolved", origin: "observed_static" };
const edges = [
  { ...edge, source: "x", target: "y" },
  { ...edge, source: "k", target: null, count: 2 },
  { ...edge, source: "z", target: "x" },
  { ...edge, source: "k", target: "j" },
  { ...edge, source: "z", target: "m" },
];
const items = [{ id: "k", parent: "x" }, { id: "j", parent: "k" },
  { id: "m", parent: "z" }, { id: "z", parent: "m" }];
assert.deepEqual(mapConnections(edges, items, "x"), {
  incoming: [edges[2]], outgoing: edges.slice(0, 2),
});
assert.deepEqual(mapConnections(edges, items, "missing"), { incoming: [], outgoing: [] });
assert.deepEqual(groupConnections([]), []);
const groups = groupConnections([
  ...edges.slice(0, 2),
  { ...edge, kind: "import_site" },
  { ...edge, resolution: "unresolved", count: 0 },
  { ...edge, origin: "unknown" },
]);
assert.deepEqual(groups.map(group => [group.label, group.resolution, group.count]), [
  ["Import", "resolved", 3], ["Import · observed, static", "resolved", 1],
  ["Import", "unresolved", 0], ["Import", "resolved", 1],
]);
assert.deepEqual(groups[0].relations, edges.slice(0, 2));
assert.equal(groups[0].origin, "observed, static");
assert.equal(groups[3].origin, "origin unknown");
assert.equal(new Set(groups.map(group => group.id)).size, 4);
assert.equal(groupConnections([{ ...edge, kind: "new-kind" }])[0].label, "new-kind");
"""
    subprocess.run(["node", "--input-type=module", "-e", script], cwd=root, check=True)
