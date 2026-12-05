# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Studio client decoders against valid and malformed HTTP replies."""

import subprocess
from pathlib import Path


def test_studio_client_operation_boundaries() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const source = await readFile("./src/archkeel/cli/assets/studio-api.js", "utf8");
const client = await import("data:text/javascript;base64," + Buffer.from(source).toString("base64"));
const {
  fetchAggregate, fetchArtifact, fetchCallStory, fetchChildren, fetchMapPage, fetchRules,
  fetchSearch, fetchStories, fetchStory, draftStory,
} = client;

let body;
let status = 200;
globalThis.fetch = async () => new Response(JSON.stringify(body), { status });
async function accepts(call, reply) {
  body = reply; status = 200;
  return call();
}
async function rejects(call, reply) {
  body = reply; status = 200;
  await assert.rejects(call);
}
const item = { id: "x", name: "X", kind: "class" };
const edge = { id: "e", source: "x", target: null, kind: "call", resolution: "unknown" };
const emptyCounts = Object.fromEntries(
  ["internal", "boundary", "external", "untargeted"].map(key =>
    [key, { drawn: 0, underlying: 0, not_drawn: 0 }]));
const map = {
  snapshot: "snapshot", parent: "system", view: "components", items: [], groups: [],
  scope_chain: [], stubs: [], edges: [], scope_counts: emptyCounts,
  next_cursor: null, total: 0, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
};
const legacyOverview = {
  snapshot: "old-snapshot", coverage: { total: {}, parts: [] }, items: [], next_cursor: null,
};
const search = { items: [item], next_cursor: null };
const children = { items: [item], next_cursor: null };
const rules = { items: [], next_cursor: null, verdict: { label: "PASS" }, freshness: "fresh" };
const aggregate = { items: [edge], next_cursor: null, origin_counts: [] };
const story = { id: "s", title: "Story", chapters: [], coverage: {}, steps: [{ node: "x", status: "claim" }] };

assert.deepEqual((await accepts(() => fetchSearch({ text: "x", limit: 1 }), search)).items, [item]);
assert.deepEqual((await accepts(() => fetchSearch({ text: "x", limit: 1 }), {
  items: [], next_cursor: null, coverage: { observed_only: false, parts: [], total: null },
})).coverage, { observed_only: false, parts: [], total: null });
await rejects(() => fetchSearch({ text: "x", limit: 1 }), { items: null, next_cursor: null });
await rejects(() => fetchSearch({ text: "x", limit: 1 }), { items: [{ ...item, id: 2 }], next_cursor: null });
await rejects(() => fetchSearch({ text: "x", limit: 1 }), { items: [item], next_cursor: "not-last-item" });

assert.equal((await accepts(() => fetchChildren("x", 1), children)).items.length, 1);
assert.equal((await accepts(() => fetchChildren("x", 1), {
  items: [], next_cursor: null, total: 0, coverage: null,
})).coverage, null);
await rejects(() => fetchChildren("x", 1), { items: {}, next_cursor: null });
await rejects(() => fetchChildren("x", 1), { items: [item], next_cursor: "bad-cursor" });

assert.equal((await accepts(() => fetchMapPage("system", "components", null, 2), map)).snapshot, "snapshot");
assert.equal((await accepts(() => fetchMapPage("system", "components", null, 2), {
  ...map, scope_complete: false, total: 4, next_cursor: "a".repeat(64) + ":2",
})).scope_complete, false);
await rejects(() => fetchMapPage("system", "components", null, 200), {
  ...map, scope_complete: false, total: null, next_cursor: "a".repeat(64) + ":400",
});
await rejects(() => fetchMapPage("system", "components", null, 2), { ...map, snapshot: undefined });
await rejects(() => fetchMapPage("system", "components", null, 2), { ...map, next_cursor: undefined });
await rejects(() => fetchMapPage("other", "components", null, 2), map);
await rejects(() => fetchMapPage("system", "wrong-view", null, 2), map);
await rejects(() => fetchMapPage("system", "components", null, 2), { ...map, scope_complete: false });
await rejects(() => fetchMapPage("system", "components", null, 2), {
  ...map, scope_complete: false, next_cursor: "bad:2",
});
const mapCursor = "a".repeat(64);
await rejects(() => fetchMapPage("system", "components", mapCursor + ":2", 2), {
  ...map, scope_complete: false, next_cursor: "b".repeat(64) + ":4",
});
assert.equal((await accepts(() => fetchMapPage("system", "components", mapCursor + ":2", 2), {
  ...map, scope_complete: false, next_cursor: mapCursor + ":4",
})).next_cursor, mapCursor + ":4");
// A declared interface between system parts carries a declared-provenance record.
const declared = { id: "i", source: "a", target: "b", kind: "interface", resolution: "declared",
  scope_class: "internal", origin: "declared", drawn: true,
  provenance: { kind: "declared", document: "d.json", contract_digest: "c", declaration_id: "x" } };
assert.equal((await accepts(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [declared], edge_total: 1,
})).edges.length, 1);
await rejects(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [{ ...declared, provenance: { kind: "declared" } }], edge_total: 1,
});
// Only a declared interface edge may carry that record.
await rejects(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [{ ...declared, kind: "call" }], edge_total: 1,
});
await rejects(() => fetchAggregate("a", 1), {
  items: [{ ...edge, provenance: declared.provenance }], next_cursor: null, origin_counts: [],
});
assert.equal((await accepts(() => fetchMapPage("system", "hierarchy", null, 2), {
  ...map, view: "hierarchy", total: null, coverage: { total: null },
})).total, null);

assert.equal((await accepts(() => fetchRules(), rules)).items.length, 0);
assert.equal((await accepts(() => fetchRules(), { ...rules, total: 0, coverage: null })).coverage, null);
await rejects(() => fetchRules(), { ...rules, items: [{ rule: "r", label: 4 }] });
await rejects(() => fetchRules(), { ...rules, freshness: "sometimes" });

assert.equal((await accepts(() => fetchAggregate("a", 1), aggregate)).items[0].id, "e");
assert.equal((await accepts(() => fetchAggregate("a", 1), {
  ...aggregate, total: null, count: null,
})).total, null);
await rejects(() => fetchAggregate("a", 1), { ...aggregate, origin_counts: [{ total: "1" }] });
await rejects(() => fetchAggregate("a", 1), { ...aggregate, items: [null] });
await rejects(() => fetchAggregate("a", 1), { ...aggregate, next_cursor: "not-last-item" });

assert.deepEqual(await accepts(() => fetchStories(), { items: [] }), []);
await rejects(() => fetchStories(), { items: [{ id: "s", title: 7 }] });
assert.deepEqual((await accepts(() => fetchStory("s"), story)).steps[0], { node: "x", status: "claim" });
await rejects(() => fetchStory("s"), { ...story, steps: [{ node: "x", status: "claim", lane: 7 }] });
await rejects(() => fetchStory("s"), { ...story, steps: [{ node: "x", status: "claim", note: 7 }] });
await rejects(() => fetchStory("s"), { ...story, steps: [{ status: "claim" }] });
assert.deepEqual((await accepts(() => fetchCallStory("e"), { items: [] })).items, []);
await rejects(() => fetchCallStory("e"), { items: [{ ...edge, source: null }] });
await rejects(() => fetchCallStory("e"), {
  items: [{ ...edge, source_owner: 4 }],
});

assert.deepEqual(await accepts(() => fetchArtifact(), legacyOverview), { kind: "verification" });
await rejects(() => fetchArtifact(), {});
await rejects(() => fetchArtifact(), { snapshot: "partial" });
await rejects(() => fetchArtifact(), { ...legacyOverview, coverage: "bad" });
await rejects(() => fetchArtifact(), { ...legacyOverview, layers: [], declared_rules: [], declarations: [] });

body = story; status = 200;
assert.equal((await draftStory({ prompt: "draft" })).id, "s");
status = 503;
await assert.rejects(() => fetchSearch({ text: "x", limit: 1 }));
"""
    subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=root,
        check=True,
        timeout=30,
    )
