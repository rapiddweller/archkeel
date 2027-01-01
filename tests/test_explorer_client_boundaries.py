# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Studio client decoders against valid and malformed HTTP replies."""

import subprocess
from pathlib import Path

import pytest

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_studio_client_operation_boundaries() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import {
  fetchAggregate, fetchArtifact, fetchCallers, fetchChildren, fetchLimitations, fetchMapPage,
  fetchRules, fetchSearch, fetchStories, fetchStory, draftStory,
} from "./src/archkeel/cli/assets/api/studio-api.js";
import { fetchContractNode } from "./src/archkeel/cli/assets/api/contract-overview.js";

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
  coverage: null, module_overview: false, module_total: null,
};
const legacyOverview = {
  snapshot: "old-snapshot", coverage: { total: {}, parts: [] }, items: [], next_cursor: null,
};
const search = { items: [item], next_cursor: null };
const children = { items: [item], next_cursor: null };
const rules = { items: [], next_cursor: null, verdict: { label: "PASS" }, freshness: "fresh" };
const aggregate = { items: [edge], next_cursor: null, origin_counts: [] };
const importRoute = {
  binding: "Mode", published_as: "Mode", reexport_chain: ["inner.Mode"], route_complete: false,
};
const importSite = { ...edge, ...importRoute, kind: "import_site" };
const story = {
  id: "s", title: "Story", chapters: [], coverage: {}, steps: [{ node: "x", status: "claim" }],
};

// One closed vocabulary: every published kind and resolution passes, any other value is refused.
const kinds = [
  "requires", "interface", "import", "import_site", "call", "source_call", "inferred_receiver",
];
const resolutions = [
  "resolved", "partially_resolved", "unresolved", "unknown", "decided", "local", "external",
  "builtin",
  "candidate", "declared",
];
for (const kind of kinds) {
  const reply = { ...aggregate, items: [{ ...edge, kind, provenance: undefined }] };
  assert.equal((await accepts(() => fetchAggregate("a", 1), reply)).items[0].kind, kind);
}
for (const resolution of resolutions) {
  const reply = { ...aggregate, items: [{ ...edge, resolution }] };
  const accepted = await accepts(() => fetchAggregate("a", 1), reply);
  assert.equal(accepted.items[0].resolution, resolution);
}
await rejects(() => fetchAggregate("a", 1), { ...aggregate, items: [{ ...edge, kind: "calls" }] });
await rejects(() => fetchAggregate("a", 1), {
  ...aggregate, items: [{ ...edge, resolution: "maybe" }],
});
await rejects(() => fetchAggregate("a", 1), { ...aggregate, items: [{ ...edge, kind: 1 }] });

assert.deepEqual((await accepts(() => fetchSearch({ text: "x", limit: 1 }), search)).items, [item]);
assert.deepEqual((await accepts(() => fetchSearch({ text: "x", limit: 1 }), {
  items: [], next_cursor: null, coverage: { observed_only: false, parts: [], total: null },
})).coverage, { observed_only: false, parts: [], total: null });
await rejects(() => fetchSearch({ text: "x", limit: 1 }), { items: null, next_cursor: null });
await rejects(() => fetchSearch({ text: "x", limit: 1 }), {
  items: [{ ...item, id: 2 }], next_cursor: null,
});
await rejects(() => fetchSearch({ text: "x", limit: 1 }), {
  items: [item], next_cursor: "not-last-item",
});

assert.equal((await accepts(() => fetchChildren("x", 1), children)).items.length, 1);
assert.equal((await accepts(() => fetchChildren("x", 1, undefined, "old"), {
  ...children, snapshot: "old",
})).snapshot, "old");
await rejects(() => fetchChildren("x", 1, undefined, "old"), { ...children, snapshot: "new" });
await rejects(() => fetchChildren("x", 1, undefined, "old"), children);
assert.equal((await accepts(() => fetchChildren("x", 1), {
  ...children, snapshot: "new"
})).snapshot, "new");
assert.equal((await accepts(() => fetchChildren("x", 1), {
  items: [], next_cursor: null, total: 0, coverage: null,
})).coverage, null);
await rejects(() => fetchChildren("x", 1), { items: {}, next_cursor: null });
await rejects(() => fetchChildren("x", 1), { items: [item], next_cursor: "bad-cursor" });
// The client sends the cursor, and a page must not repeat the cursor item.
assert.equal((await accepts(() => fetchChildren("x", 1, "before"), children)).items.length, 1);
await rejects(() => fetchChildren("x", 1, item.id), children);
// A published parameter shape is checked like a return shape; an unknown shape is refused.
const shaped = { ...item, parameters: [{ name: "a", annotation: "str",
  shape: { shape: "primitive", text: "str", name: "str" } }] };
const acceptedShape = await accepts(() => fetchChildren("x", 1), { ...children, items: [shaped] });
assert.equal(acceptedShape.items.length, 1);
await rejects(() => fetchChildren("x", 1), {
  ...children,
  items: [{ ...item, parameters: [{ name: "a", shape: { shape: "invented", text: "str" } }] }],
});

// A contract document (S1): the path and the whole marker-6 file, or neither (no marker, no node).
const target = { snapshot: "s", artifact: { kind: "target", contract_revision: "r" } };
const node = () => fetchContractNode("component:api", "s", "r");
const six = { ...target, contract_path: "api/.archkeel.json", contract_document: { id: "api" } };
assert.deepEqual(await accepts(node, six), { path: "api/.archkeel.json", node: { id: "api" } });
assert.deepEqual(await accepts(node, target), { path: null, node: null });
await rejects(node, { ...six, contract_document: undefined });
await rejects(node, { ...six, contract_path: undefined });
await rejects(node, { ...six, contract_document: [1] });
// A retired key is refused, not read: the marker and the marker-5 node.
await rejects(node, { ...six, contract_marker: "archkeel-contract-6" });
await rejects(node, { ...six, contract_node: { id: "api" } });

const mapPage = () => fetchMapPage("system", "components", null, 2);
assert.equal((await accepts(mapPage, map)).snapshot, "snapshot");
assert.equal((await accepts(() => fetchMapPage("system", "components", null, 2), {
  ...map, scope_complete: false, total: 4, next_cursor: "a".repeat(64) + ":2",
})).scope_complete, false);
await rejects(() => fetchMapPage("system", "components", null, 200), {
  ...map, scope_complete: false, total: null, next_cursor: "a".repeat(64) + ":400",
});
await rejects(() => fetchMapPage("system", "components", null, 2), { ...map, snapshot: undefined });
await rejects(mapPage, { ...map, next_cursor: undefined });
// The generated validator is the one authority for the shape (AD-3419).
// These replies pass every other check.
await rejects(mapPage, { ...map, invented_key: 1 });
// The reason comes with the failure. A client-check failure after a schema failure
// must not repeat the old error.
body = { ...map, invented_key: 1 };
await assert.rejects(mapPage, /invented_key/);
body = { ...map, parent: "elsewhere" };
await assert.rejects(mapPage, error =>
  /client|check failed/.test(error.message) && !/invented_key/.test(error.message));
await rejects(mapPage, { ...map, module_total: undefined });
await rejects(mapPage, { ...map, group_total: -1 });
// Codex findings (#2486, #2498): a reply with every supported declared-UML key and a part
// on edge evidence is valid.
const richUml = { schema_version: "1.3.0",
  scopes: [{ scope_id: "s", mode: "open", rationale: "r", provenance: ["p"],
    entity_kinds: ["method"] }],
  entities: [{ id: "e", kind: "class", qualified_name: "a.E", language: "python",
    responsibilities: ["Do."], modifiers: ["static"], file_path: "a/e.py", initializer: "1",
    provenance: ["p"] }],
  relationships: [{ id: "r", kind: "references", source_id: "e", target_id: "e", expression: "x",
    provenance: ["p"] }] };
const rich = await accepts(mapPage, { ...map, declared_uml: richUml });
assert.equal(rich.declared_uml.entities.length, 1);
await rejects(mapPage, { ...map, declared_uml: { ...richUml, invented: 1 } });
const partEdge = { ...edge, scope_class: "internal", origin: "observed_static", drawn: true,
  evidence: [{ path: "a.py", line: 1, part: "first" }] };
const withPart = await accepts(mapPage, { ...map, edges: [partEdge], edge_total: 1 });
assert.equal(withPart.edges.length, 1);
// What the schema leaves open stays a client check: the TypeShape grammar of a map node.
const placedItem = { ...item, kind: "function", parent: "system" };
await rejects(mapPage, { ...map, items: [{ ...placedItem,
  parameters: [{ name: "a", shape: { shape: "invented", text: "x" } }] }] });
await rejects(mapPage, { ...map, items: [{ ...placedItem,
  returns_shape: { shape: "invented", text: "x" } }] });
await rejects(mapPage, { ...map,
  scope_counts: { ...emptyCounts, internal: { drawn: 0, underlying: 0 } } });
const visibility = { kind: "package", basis: "declared", spelling: "pub(crate)" };
const classifier = {
  ...item, visibility_detail: visibility, class_kind: "enum", enum_members: ["Ready"],
};
const integer = { shape: "primitive", text: "int", name: "int" };
const named = { shape: "named", text: "Box", binding: { binding: "imported", target: "test.Box" } };
const shape = {
  shape: "union", text: "list[int] | None", arms: [
    { shape: "collection", text: "list[int]", family: "sequence", name: "list",
      args: [integer], open_end: false },
    { shape: "nothing" },
  ],
};
const callable = { ...item, kind: "function", returns_shape: shape };
const tuple = { shape: "collection", text: "tuple[int, int]", family: "tuple", name: "tuple",
  args: [integer, integer], open_end: false };
assert.deepEqual((await accepts(mapPage, {
  ...map, items: [{ ...classifier, parent: "system" }], total: 1,
})).items, [{ ...classifier, parent: "system" }]);
assert.deepEqual((await accepts(() => fetchChildren("x", 1), {
  ...children, items: [callable],
})).items, [callable]);
const searchPage = () => fetchSearch({ text: "x", limit: 1 });
const defined = { ...named, binding: { binding: "defined", target: "test.Box",
  definition_id: "RSDEF-box", definition_element: item.id } };
const applied = {
  shape: "applied", text: "Result[Box, int]", head: named, args: [defined, integer],
};
const indexed = { ...callable, returns_shape: applied, returns_error_index: 1 };
assert.deepEqual((await accepts(searchPage, { ...search, items: [indexed] })).items, [indexed]);
const exactSearch = globalThis.fetch;
globalThis.fetch = async url => {
  assert.equal(new URL(url, "http://localhost").searchParams.get("id"), item.id);
  return exactSearch();
};
const exactPage = () => fetchSearch({ id: item.id, limit: 1 });
assert.deepEqual((await accepts(exactPage, search)).items, [item]);
globalThis.fetch = exactSearch;
assert.deepEqual((await accepts(searchPage, {
  ...search, items: [{ ...classifier, visibility_detail: { ...visibility, spelling: null } }],
})).items[0].visibility_detail, { ...visibility, spelling: null });
for (const returns_shape of [
  tuple,
  { shape: "unannotated" },
  { shape: "dynamic", text: "Any", name: "Any" },
  { shape: "literal", text: "Literal[1]", plain: true },
  { shape: "annotated", text: "Annotated[int, 1]", inner: integer },
  { shape: "applied", text: "Box[int]", head: named, args: [integer] },
  { shape: "forward", text: "'Box'" },
  { shape: "unreadable", text: "1", cause: "not_a_type_form" },
  { ...named, binding: { binding: "unproven", cause: "unbound" } },
  { ...named, binding: { binding: "unproven", cause: "missing_compiler_evidence" } },
  { ...named, binding: { binding: "unproven", cause: "missing_definition" } },
  { ...named, binding: { binding: "unproven", cause: "unsupported_form" } },
]) {
  const result = await accepts(searchPage, { ...search, items: [{ ...callable, returns_shape }] });
  assert.deepEqual(result.items[0].returns_shape, returns_shape);
}
for (const fields of [
  { visibility_detail: { kind: "public", basis: "declared" } },
  { visibility_detail: { ...visibility, spelling: 1 } },
  { class_kind: null },
  { enum_members: ["Ready", 1] },
  { returns_shape: null },
  { returns_shape: { ...tuple, family: "unknown" } },
  { returns_shape: { shape: "unknown" } },
  { returns_shape: { ...shape, arms: [{ shape: "unknown" }] } },
  { returns_shape: { shape: "literal", text: "Literal[1]", plain: "true" } },
  { returns_shape: { ...named, binding: { binding: "imported" } } },
  { returns_shape: { ...defined, binding: { ...defined.binding, definition_id: 3 } } },
  { returns_shape: { ...defined, binding: { ...defined.binding, definition_element: 3 } } },
  { returns_shape: { ...named, binding: {
    binding: "defined", target: "test.Box", definition_element: item.id,
  } } },
  { returns_shape: { ...named, binding: { binding: "unproven", cause: "unknown" } } },
  { returns_shape: { shape: "unannotated", text: "int" } },
  { returns_shape: applied, returns_error_index: 2 },
  { returns_shape: applied, returns_error_index: -1 },
  { returns_shape: applied, returns_error_index: 0.5 },
  { returns_shape: applied, returns_error_index: null },
  { returns_shape: named, returns_error_index: 0 },
]) {
  await rejects(searchPage, { ...search, items: [{ ...item, ...fields }] });
}
await rejects(() => fetchMapPage("other", "components", null, 2), map);
await rejects(() => fetchMapPage("system", "wrong-view", null, 2), map);
await rejects(mapPage, { ...map, scope_complete: false });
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
// A relation kind outside the closed list is refused at the client, on a map page too.
const observed = {
  ...declared, kind: "call", origin: "observed_static", resolution: "resolved",
  provenance: undefined,
};
assert.equal((await accepts(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [observed], edge_total: 1,
})).edges.length, 1);
await rejects(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [{ ...observed, kind: "new-kind" }], edge_total: 1,
});
// A resolved call publishes reason: null; a number is still refused.
assert.equal((await accepts(() => fetchAggregate("a", 1), {
  items: [{ ...edge, resolution: "resolved", reason: null }], next_cursor: null, origin_counts: [],
})).items.length, 1);
await rejects(() => fetchAggregate("a", 1), {
  items: [{ ...edge, reason: 3 }], next_cursor: null, origin_counts: [],
});
// Only a declared interface edge may carry that record.
await rejects(() => fetchMapPage("system", "components", null, 2), {
  ...map, edges: [{ ...declared, kind: "call" }], edge_total: 1,
});
await rejects(() => fetchAggregate("a", 1), {
  items: [{ ...edge, provenance: declared.provenance }], next_cursor: null, origin_counts: [],
});
// Aggregate rejects duplicate IDs and repeating the cursor item.
await rejects(() => fetchAggregate("a", 2), {
  items: [edge, edge], next_cursor: null, origin_counts: [],
});
await rejects(() => fetchAggregate("a", 1, edge.id), {
  items: [edge], next_cursor: null, origin_counts: [],
});
// declaration_target only fits open calls without a target and with non-empty fields.
const hintEdge = { ...edge, declaration_target: { id: "d1", name: "orders.get" } };
assert.deepEqual(
  (await accepts(() => fetchAggregate("a", 1), {
    items: [hintEdge], next_cursor: null, origin_counts: [],
  })).items[0].declaration_target,
  hintEdge.declaration_target,
);
for (const badHint of [
  { ...hintEdge, resolution: "resolved" },
  { ...hintEdge, resolution: "partially_resolved" },
  { ...hintEdge, target: "d1" },
  { ...hintEdge, kind: "import_site" },
  { ...hintEdge, declaration_target: { id: "", name: "orders.get" } },
  { ...hintEdge, declaration_target: { id: "d1", name: "" } },
]) {
  await rejects(() => fetchAggregate("a", 1), {
    items: [badHint], next_cursor: null, origin_counts: [],
  });
}
// Caller decoder rejects wrong declaration targets, contradictions, duplicates, and bad pages.
const callerSite = {
  relation: "call:1", caller: "c1", caller_name: "pay", on_page: true, path: "a.py", line: 3,
  declaration_id: "el1", declaration_origin: "snapshot", resolution: "source_candidate",
  detail: null, text: "f()", text_cut: false,
};
const callerReply = {
  index_state: "complete", index: "i1", snapshot: "s1", checked_at: "2027-01-01T00:00:00Z",
  page_change: null, reason: null, items: [callerSite], total: 1, next_cursor: null,
  gaps: [], limitations: [], limitations_total: 0,
};
const getCallers = () => fetchCallers("el1", {}, new AbortController().signal);
assert.equal((await accepts(getCallers, callerReply)).state, "complete");
for (const badReply of [
  { ...callerReply, items: [{ ...callerSite, declaration_id: "other" }] },
  { ...callerReply, items: [{ ...callerSite, declaration_origin: undefined }] },
  { ...callerReply, items: [{ ...callerSite, declaration_id: undefined }] },
  { ...callerReply, items: [{ ...callerSite, resolution: "resolved" }] },
  { ...callerReply, items: [{ ...callerSite, resolution: "partially_resolved" }] },
  { ...callerReply, items: [{ ...callerSite, relation: "" }] },
  { ...callerReply, items: [callerSite, callerSite], total: 2 },
  { ...callerReply, total: 0 },
  { ...callerReply, next_cursor: "" },
  { ...callerReply, items: [], total: 1, next_cursor: "i1:0" },
]) {
  await rejects(getCallers, badReply);
}
assert.equal((await accepts(() => fetchMapPage("system", "hierarchy", null, 2), {
  ...map, view: "hierarchy", total: null, coverage: { total: null },
})).total, null);

assert.equal((await accepts(() => fetchRules(), rules)).items.length, 0);
assert.equal((await accepts(() => fetchRules(), {
  ...rules, total: 0, coverage: null,
})).coverage, null);
await rejects(() => fetchRules(), { ...rules, items: [{ rule: "r", label: 4 }] });
await rejects(() => fetchRules(), { ...rules, freshness: "sometimes" });

// A limitation page states its total and whether it is cut (AD-4421). A wrong shape is refused.
const limitation = {
  index: 0, producer: "typescript", cause: "diagnostic", producer_version: "7.1.0",
  reason: { text: "TS2322: x", untrusted: true, truncated: false },
  code: "TS2322", file: "a.ts", line: 1, column: 0,
};
const limits = {
  frame: true, items: [limitation], total: 3, shown: 1, recorded: true,
  truncated: true, next_cursor: "0",
};
const cut = await accepts(() => fetchLimitations(), limits);
assert.deepEqual(
  [cut.items.length, cut.total, cut.truncated, cut.items[0].reason], [1, 3, true, "TS2322: x"]);
assert.equal(cut.items[0].reason_truncated, false);
assert.equal((await accepts(() => fetchLimitations(), {
  ...limits, items: [{ ...limitation, reason: { ...limitation.reason, truncated: true } }],
})).items[0].reason_truncated, true);
await rejects(() => fetchLimitations(), { ...limits, truncated: "yes" });
await rejects(() => fetchLimitations(), { ...limits, items: [{ ...limitation, reason: "bare" }] });
await rejects(() => fetchLimitations(), {
  ...limits, items: [{ ...limitation, reason: { text: "x", untrusted: true } }],
});
await rejects(() => fetchLimitations(), { ...limits, total: -1 });
await rejects(() => fetchLimitations(), { ...limits, recorded: undefined });
await rejects(() => fetchLimitations(), { ...limits, frame: undefined });
const unrecorded = await accepts(() => fetchLimitations(), { ...limits, recorded: false });
assert.equal(unrecorded.recorded, false);

assert.equal((await accepts(() => fetchAggregate("a", 1), aggregate)).items[0].id, "e");
assert.deepEqual((await accepts(() => fetchAggregate("a", 1), {
  ...aggregate, items: [importSite],
})).items, [importSite]);
await rejects(() => fetchAggregate("a", 1), {
  ...aggregate, items: [{ ...importSite, route_complete: "false" }],
});
assert.equal((await accepts(() => fetchAggregate("a", 1), {
  ...aggregate, total: null, count: null,
})).total, null);
await rejects(() => fetchAggregate("a", 1), { ...aggregate, origin_counts: [{ total: "1" }] });
await rejects(() => fetchAggregate("a", 1), { ...aggregate, items: [null] });
await rejects(() => fetchAggregate("a", 1), { ...aggregate, next_cursor: "not-last-item" });

assert.deepEqual(await accepts(() => fetchStories(), { items: [] }), []);
await rejects(() => fetchStories(), { items: [{ id: "s", title: 7 }] });
const step = { node: "x", status: "claim" };
assert.deepEqual((await accepts(() => fetchStory("s"), story)).steps[0], step);
await rejects(() => fetchStory("s"), { ...story, steps: [{ ...step, lane: 7 }] });
await rejects(() => fetchStory("s"), { ...story, steps: [{ ...step, note: 7 }] });
await rejects(() => fetchStory("s"), { ...story, steps: [{ status: "claim" }] });

assert.deepEqual(await accepts(() => fetchArtifact(), legacyOverview), { kind: "verification" });
await rejects(() => fetchArtifact(), {});
await rejects(() => fetchArtifact(), { snapshot: "partial" });
await rejects(() => fetchArtifact(), { ...legacyOverview, coverage: "bad" });
await rejects(() => fetchArtifact(), {
  ...legacyOverview, layers: [], declared_rules: [], declarations: [],
});
// The identity of the overview (AD-3418): the names and the nulls that the Data owner publishes.
const identity = {
  git_head: "a".repeat(40), dirty: false,
  parts: [{ part: "core", git_head: "a".repeat(40), dirty: false, source_digest: "b".repeat(64) }],
  contract_digest: "sha256:" + "c".repeat(64), contract_revision: null,
};
// An overview with no artifact and with an identity is still the old shape: AD-3418 adds the key.
assert.deepEqual(await accepts(() => fetchArtifact(), { ...legacyOverview, identity }),
  { kind: "verification", identity });
await rejects(() => fetchArtifact(), { ...legacyOverview, identity: { ...identity, git_head: 7 } });
const withIdentity = { ...legacyOverview, artifact: { kind: "verification" }, identity };
const identityOf = async (reply) => (await accepts(() => fetchArtifact(), reply)).identity;
assert.deepEqual(await identityOf(withIdentity), identity);
const unstated = {
  git_head: null, dirty: null, parts: [], contract_digest: null, contract_revision: null,
};
assert.deepEqual(await identityOf({ ...withIdentity, identity: unstated }), unstated);
assert.equal(await identityOf({ ...withIdentity, identity: undefined }), undefined);
for (const bad of [
  { ...identity, git_head: 7 }, { ...identity, dirty: "no" },
  { ...identity, parts: [{ part: "core" }] }, { ...identity, contract_digest: undefined },
  { ...identity, parts: "none" },
]) await rejects(() => fetchArtifact(), { ...withIdentity, identity: bad });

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


def test_workspace_scope_requests_and_facets() -> None:
    root = Path(__file__).resolve().parents[1]
    script = """
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const source = await readFile("./src/archkeel/cli/assets/workspace/workspace-state.js", "utf8");
const {
  beginScope, facets, finishScope, failScope, facetRefusal, initialScope, mapScope,
  relationshipOptions,
} = await import("data:text/javascript;base64," + Buffer.from(source).toString("base64"));

const core = { id: "part:core", name: "Rust core", kind: "part" };
const layer = { id: "layer", name: "Foundation", parent: core.id, kind: "layer" };
const start = initialScope();
const coreRequest = beginScope(start, core);
const layerRequest = beginScope(coreRequest, layer);
const reply = {
  snapshot: "s1", parent: layer.id, scope_chain: [core, layer], groups: [], items: [],
};

assert.equal(finishScope(layerRequest, coreRequest.request, reply), layerRequest);
assert.equal(failScope(layerRequest, coreRequest.request, "late error"), layerRequest);
assert.deepEqual(layerRequest.scope.map(item => item.id), ["system"]);
const ready = finishScope(layerRequest, layerRequest.request, reply);
assert.deepEqual(ready.scope.map(item => item.id), ["system", "part:core", "layer"]);
assert.equal(ready.response, reply);
const back = beginScope(ready, ready.scope[0]);
const failed = failScope(back, back.request, "unavailable");
assert.equal(failed.response, reply);
assert.deepEqual(failed.scope, ready.scope);
assert.equal(failed.error, "unavailable");
const coreReady = finishScope(coreRequest, coreRequest.request, {
  snapshot: "s1", parent: core.id, scope_chain: [core], groups: [layer], items: [],
});
const groupRequest = beginScope(coreReady, layer);
assert.deepEqual(finishScope(groupRequest, groupRequest.request, {
  snapshot: "s1", parent: layer.id, scope_chain: [core],
}).scope.map(item => item.id), ["system", "part:core", "layer"]);
assert.equal(finishScope(groupRequest, groupRequest.request, {
  snapshot: "s1", parent: layer.id, scope_chain: [],
}).status, "error");
assert.equal(mapScope(core), "components");
assert.equal(mapScope(layer), "contents");

assert.equal(facetRefusal("structure", "target", false), null);
assert.equal(facetRefusal("declared", "target", false), null);
assert.match(facetRefusal("calls", "target", false), /no source scan/);
assert.match(facetRefusal("interfaces", "discovery", false), /no contract/);
assert.match(facetRefusal("declared", "verification", true), /no contract/);
assert.equal(facets.some(facet => facet.id === "diff"), false);
const scope = { edges: [
  { kind: "import", drawn: true, target: "library" },
  { kind: "import_site", drawn: true, target: "library" },
  { kind: "call", drawn: false, target: null },
  { kind: "requires", drawn: true, target: "peer" },
] };
assert.deepEqual(relationshipOptions(scope, "discovery"), [
  { id: "imports", label: "Imports", count: 2 },
  { id: "calls", label: "Calls", count: 0 },
]);
assert.deepEqual(relationshipOptions({ edges: [] }, "verification"), []);
"""
    subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=root,
        check=True,
        timeout=30,
    )
