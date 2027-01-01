# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that the Whiteboard lays out and draws only published data."""

import subprocess
from pathlib import Path

import pytest

pytestmark = pytest.mark.usefixtures("studio_assets")


def check_javascript(script: str) -> None:
    root = Path(__file__).resolve().parents[1]
    subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=root,
        check=True,
        timeout=30,
    )


def test_whiteboard_page() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import {
  cardDetails, cardKind, moduleLabels, scopeModuleSummary,
} from "./src/archkeel/cli/assets/whiteboard/card-details.js";
import {
  bundleRelations, selectRelations, relationSummary,
} from "./src/archkeel/cli/assets/whiteboard/relations.js";
import {
  buildLayoutGraph, connectionAnchors, focusMap, pageItems,
} from "./src/archkeel/cli/assets/whiteboard/layout.js";
import { readLayout } from "./src/archkeel/cli/assets/uml/placement.js";

assert.equal(cardKind({kind:"class",class_kind:"enum"}, true), "«enum»");
assert.equal(cardKind({kind:"class",class_kind:"protocol"}, true), "«protocol»");
assert.equal(cardKind({kind:"class"}, true), "«class»");
assert.equal(cardKind({kind:"class",class_kind:"protocol",language:"rust"}, true), "«trait»");
assert.equal(cardKind({kind:"class",class_kind:"class",language:"rust"}, true), "«struct»");
assert.equal(cardKind({kind:"class",class_kind:"protocol",language:"typescript"}, true),
  "«interface»");
assert.equal(cardKind({kind:"class",class_kind:"protocol",language:"python"}, true), "«protocol»");
assert.equal(cardKind({kind:"function"}, true), "«function»");
const group = { id: "layer", name: "Layer", kind: "layer" };
const a = { id: "a", name: "A", kind: "component", parent: "layer",
  public_names: [{ identity: "secret", display_name: "secret" }],
  public: ["alias"], planned: ["later"] };
const b = { id: "b", name: "B", kind: "component", parent: "layer" };
const outside = { id: "stub", name: "Outside", kind: "component", stub: true };
const edge = { id: "one", source: a.id, target: b.id, kind: "requires", drawn: true,
  scope_class: "internal", count: 4, aggregate: true };
const edges = [edge,
  { ...edge, id: "two", drawn: false },
  { ...edge, id: "three", target: "missing" },
  { ...edge, id: "four", target: outside.id, scope_class: "boundary" },
  { ...edge, id: "five", kind: "import_site" },
  { ...edge, id: "six", kind: "source_call" },
  { ...edge, id: "seven", kind: "interface" },
  { ...edge, id: "eight", kind: "future" },
  { ...edge, id: "nine", target: null, drawn: false },
];
const scope_counts = {
  internal: { drawn: 6, underlying: 30, not_drawn: 6 },
  boundary: { drawn: 1, underlying: 5, not_drawn: 1 },
  external: { drawn: 0, underlying: 13, not_drawn: 13 },
  untargeted: { drawn: 0, underlying: 17, not_drawn: 17 },
};
const page = { parent: "part", items: [a, b], groups: [group], stubs: [outside], scope_counts };
const ids = new Set([a.id, b.id, group.id, outside.id]);
const declared = selectRelations(edges, "declared", ids);
assert.deepEqual(declared.drawn.map(edge => edge.id), ["one", "four"]);
assert.equal(declared.drawn[0], edge);
assert.deepEqual(declared.notDrawn, { otherFacet: 4, publisher: 2, missingEndpoint: 1 });
assert.deepEqual(selectRelations(edges, "imports", ids).drawn.map(edge => edge.id), ["five"]);
assert.deepEqual(selectRelations(edges, "calls", ids).drawn.map(edge => edge.id), ["six"]);
assert.deepEqual(selectRelations(edges, "interfaces", ids).drawn.map(edge => edge.id), ["seven"]);
for (const facet of ["structure", "diff", "unknown", "toString"]) {
  assert.deepEqual(selectRelations(edges, facet, ids).drawn, []);
}
assert.deepEqual(relationSummary(scope_counts), { outside: 35, publisherNotDrawn: 37 });
assert.deepEqual(cardDetails(a), ["1 public", "1 planned"]);
assert.deepEqual(cardDetails({ ...a, public_names: undefined }), ["1 public", "1 planned"]);
assert.deepEqual(cardDetails({ ...b, module_count: null }), ["not measured"]);
assert.deepEqual(cardDetails({ ...b, module_count: undefined }), []);
assert.deepEqual(cardDetails({ ...b, module_count: 5 }), ["5 subtree"]);
assert.deepEqual(
  cardDetails({ ...b, direct_module_count: 1, module_count: 4, direct_child_count: 2 }),
  ["1 direct", "4 subtree", "2 subcomponents"],
);
assert.deepEqual(
  cardDetails({ ...b, direct_module_count: 0, module_count: 2, direct_child_count: 2 }),
  ["0 direct", "2 subtree", "2 subcomponents"],
);
assert.deepEqual(
  cardDetails({ ...b, direct_module_count: null, module_count: null, direct_child_count: 1 }),
  ["direct: not measured", "subtree: not measured", "1 subcomponent"],
);
const adapterOwner = { ...b, direct_module_count: 1, module_count: 4, direct_child_count: 2 };
assert.equal(
  scopeModuleSummary(adapterOwner, 1, { complete: true }),
  "1 direct · 4 in subtree",
);
assert.equal(
  scopeModuleSummary(adapterOwner, 0, { complete: false }),
  "0 shown · 1 direct · 4 in subtree",
);
assert.equal(
  scopeModuleSummary(adapterOwner, 0, { complete: true, filtered: true }),
  "0 shown · 1 direct · 4 in subtree",
);
assert.equal(
  scopeModuleSummary(
    { ...b, direct_module_count: null, module_count: null }, 0, { complete: true },
  ),
  "direct: not measured · subtree: not measured",
);
assert.equal(
  scopeModuleSummary({ ...b, module_count: 4 }, 1, { complete: true }),
  "4 in subtree",
);
const emptyOwner = { ...b, direct_module_count: 0, module_count: 2, direct_child_count: 2 };
assert.equal(
  scopeModuleSummary(emptyOwner, 0, { complete: true }),
  "0 direct · 2 in subtree",
);
assert.equal(
  scopeModuleSummary(emptyOwner, 0, { complete: false }),
  "0 shown · 0 direct · 2 in subtree",
);
assert.equal(scopeModuleSummary(b, 1, { complete: true }), null);
assert.deepEqual(cardDetails({ kind: "method", parameters: [{ name: "arg", annotation: "T" }],
  returns: "R", signature_complete: false }), ["(arg: T) → R · incomplete"]);
assert.deepEqual(cardDetails({ kind: "function" }), ["Signature not available"]);
assert.deepEqual(cardDetails({ kind: "method", parameters: [{ name: "self", annotation: null }],
  returns: "usize", signature_complete: true }), ["(self) → usize"]);
assert.deepEqual(cardDetails({ kind: "constant", annotation: "u32" }), ["u32"]);
assert.equal(cardKind({ ...a, language_unknown: true }, true), "Package group · language unknown");
assert.equal(cardKind({ ...a, languages: ["rust"] }, true), "Package group · rust");
assert.equal(cardKind({ ...a, languages: ["rust"], language_unknown: true }, true),
  "Package group · rust, language unknown");
assert.equal(cardKind(a, false), "«component»");
assert.equal(cardKind({ ...a, kind: "directory", language: "rust" }, false), "Directory · rust");
assert.equal(cardKind({ ...a, kind: "file_group" }, false), "Inventory range");
const modules = [
  { id: "m", name: "native.lib", kind: "module" },
  { id: "n", name: "native.lib.types.node", kind: "module" },
];
assert.deepEqual([...moduleLabels(modules)], [["m", "lib"], ["n", "types.node"]]);
assert.equal(moduleLabels([...modules, { id: "x", name: "other", kind: "module" }]).size, 0);

const bundles = bundleRelations(pageItems(page), page, declared.drawn, new Set());
const { graph: input, vertical } = buildLayoutGraph(
  { ...page, stubs: bundles.stubs }, bundles.lines);
assert.equal(vertical, false);
assert.equal(input.layoutOptions["elk.edgeRouting"], "ORTHOGONAL");
assert.deepEqual(input.children.map(node => node.id), ["layer", "stub"]);
assert.deepEqual(input.children[0].children.map(node => node.id), ["a", "b"]);
assert.equal(input.children[0].children[0].height, input.children[0].children[1].height);
assert.deepEqual(input.edges.map(edge => edge.id), ["one", "four"]);
assert.deepEqual(input.edges[0].targets, ["b"]);
const focused = focusMap({ ...page, stubs: bundles.stubs }, bundles.lines,
  bundles.internal, "both", "a");
assert.deepEqual(focused.page.groups.map(item => item.id), ["layer"]);
assert.deepEqual(focused.page.items.map(item => item.id), ["a", "b"]);
assert.deepEqual(focused.page.stubs.map(item => item.id), ["stub"]);
assert.deepEqual(focused.lines.map(line => line.relations[0].id), ["one", "four"]);
assert.equal(buildLayoutGraph(focused.page, focused.lines).graph.children.length, 2);
const cyclic = { ...page, groups: [{ ...group, parent: "layer" }] };
assert.equal(focusMap(cyclic, bundles.lines, bundles.internal, "both", "a").page.groups.length, 1);
assert.equal(focusMap(page, bundles.lines, bundles.internal, "both", "missing")
  .page.items.length, 0);
const groupFocus = focusMap(page, bundles.lines, bundles.internal, "out", "layer");
assert.deepEqual(groupFocus.lines.map(line => line.relations[0].id), ["one", "four"]);
assert.deepEqual(groupFocus.page.items.map(item => item.id), ["a", "b"]);
const internalBundle = { source: outside, target: outside, kind: "requires", origin: "declared",
  relations: [edge] };
assert.deepEqual(connectionAnchors([internalBundle], [{ id: "solo", kind: "component" }])
  .map(({ item, count }) => [item.id, count]), [["stub", 1], ["solo", 0]]);
const sameLabel = { ...outside, id: "distinct", name: outside.name };
assert.equal(connectionAnchors([{ ...internalBundle, target: sameLabel }], []).length, 2);
const qualified = moduleLabels([{ id: "main", name: "left.main.reader", kind: "module" },
  { id: "other", name: "right.other.reader", kind: "module" }], true);
assert.equal(qualified.get("main"), "main.reader");
assert.equal(qualified.get("other"), "other.reader");
const hiddenBundle = { ...internalBundle, source: group, target: group };
const internals = new Map([["stub", [internalBundle]], ["layer", [hiddenBundle]]]);
for (const mode of ["in", "out", "both"]) {
  const onlyStub = focusMap(page, [], internals, mode, "stub");
  assert.deepEqual(onlyStub.page.stubs.map(item => item.id), ["stub"]);
  assert.deepEqual([...onlyStub.internal.keys()], ["stub"]);
}
const parentOnly = focusMap(page, [bundles.lines[0]], internals, "both", "b");
assert.deepEqual(parentOnly.page.groups.map(item => item.id), ["layer"]);
assert.equal(parentOnly.internal.size, 0);
const groupInternal = focusMap(page, [], internals, "both", "layer");
assert.deepEqual([...groupInternal.internal.keys()], ["layer"]);
const collapsedBundle = bundleRelations(pageItems(page), page, declared.drawn,
  new Set(["layer"]));
assert.equal(collapsedBundle.internal.get("layer").length, 1);
const collapsedFocus = focusMap(page, collapsedBundle.lines, collapsedBundle.internal,
  "both", "layer");
assert.equal(collapsedFocus.internal.get("layer").length, 1);
assert.equal(collapsedFocus.lines.length, 1);
const shared = { id: "outside-group", name: "Outside group", kind: "directory" };
const x = { ...outside, id: "stub-x", context: [shared] };
const y = { ...outside, id: "stub-y", context: [shared] };
const stubPage = { ...page, stubs: [x, y] };
const stubEdge = { ...edge, id: "stub-internal", source: x.id, target: y.id };
const stubBundle = bundleRelations(pageItems(stubPage), stubPage, [stubEdge], new Set());
const stubFocus = focusMap({ ...stubPage, stubs: stubBundle.stubs }, stubBundle.lines,
  stubBundle.internal, "both", shared.id);
assert.deepEqual(stubFocus.page.stubs.map(item => item.id), [shared.id]);
assert.equal(stubFocus.internal.get(shared.id)[0].relations[0].id, "stub-internal");



assert.deepEqual(buildLayoutGraph({ ...page, stubs: [] }, []).graph.children.map(node => node.id),
  ["layer"]);
const ranked = buildLayoutGraph({
  ...page, items: [{ ...a, parent: "first" }, b],
  groups: [
    { ...group, id: "last", layer_rank: 0 },
    { ...group, layer_rank: null },
    { ...group, id: "first", layer_rank: 2 },
  ],
}, []);
assert.equal(ranked.vertical, true);
const firstThree = ranked.graph.children.slice(0, 3);
assert.deepEqual(firstThree.map(node => node.id), ["first", "last", "layer"]);
assert.deepEqual(firstThree.map(node => node.layoutOptions["elk.partitioning.partition"]),
  ["0", "1", "2"]);
assert.equal(firstThree[0].layoutOptions["elk.nodeSize.minimum"], "(62,258)");
assert.equal(firstThree[1].layoutOptions["elk.nodeSize.minimum"], "(258,62)");
const placed = readLayout({ id: "part", children: [{
  id: "layer", x: 100, y: 200, width: 250, height: 300, children: [
    { id: "a", x: 10, y: 20, width: 50, height: 60 },
    { id: "b", x: 10, y: 120, width: 50, height: 60 },
  ], edges: [{ id: "one", sources: ["a"], targets: ["b"], sections: [
    { id: "s", startPoint: { x: 35, y: 80 }, endPoint: { x: 35, y: 120 } },
  ] }],
}] });
assert.equal(placed.nodes[1].parentId, "layer");
assert.deepEqual(placed.nodes[1].position, { x: 10, y: 20 });
assert.deepEqual(placed.routes.get("one"), [[{ x: 135, y: 280 }, { x: 135, y: 320 }]]);
const many = Array.from({length: 25}, (_, i) => ({...a, id: "c" + i, parent: "system"}));
const links = Array.from({length: 105}, (_, i) => ({
  source: many[Math.floor(i/15)], target: many[10 + i%15],
  kind: "requires", origin: "declared", relations: [{...edge, id: "edge" + i}],
}));
const dense = buildLayoutGraph({parent:"system", groups:[], items:many, stubs:[]}, links);
assert.equal(dense.graph.layoutOptions["elk.algorithm"], "layered");
assert.equal(dense.graph.layoutOptions["elk.direction"], "RIGHT");
assert.deepEqual(dense.graph.edges.map(e => e.id), links.map(l => l.relations[0].id));
"""
    )


def test_whiteboard_layer_disclosure() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import { layerOverview, layerPage } from "./src/archkeel/cli/assets/whiteboard/layers.js";
import { pageItems } from "./src/archkeel/cli/assets/whiteboard/layout.js";
import {
  bundleRelations, selectRelations,
} from "./src/archkeel/cli/assets/whiteboard/relations.js";

const groups = ["Collector", "Model", "Core"].map(name =>
  ({ id: name, name, kind: "layer", parent: "part" }));
const item = (id, parent, fields = {}) => ({ id, parent, kind: "component", name: id, ...fields });
const a = item("a", "Collector", { public_names: [{ identity: "api", display_name: "api" }] });
const b = item("b", "Collector");
const c = item("c", "Model", { display_name: "Model reader", public: ["read", "write"] });
const d = item("d", "Core");
const owner = { id: "outside-layer", name: "Outside layer", kind: "layer", parent: "neighbour" };
const u = item("u", owner.id, { stub: true, context: [owner] });
const v = item("v", owner.id, { stub: true, context: [owner] });
const w = item("w", "unpublished-owner", { stub: true });
const items = [
  a, b, c, d, ...Array.from({ length: 36 }, (_, i) => item(`extra${i}`, "Core")),
  item("ungrouped", "unpublished"),
];
const page = { parent: "part", items, groups, stubs: [u, v, w] };
assert.equal(layerOverview({ ...page, items: items.slice(0, 40) }), null);
assert.equal(layerOverview({ ...page, groups: [] }), null);
const overview = layerOverview(page);
assert.deepEqual(overview.get("Collector"), { count: 2, publicCount: 1 });
assert.deepEqual(overview.get("Model"), { count: 1, publicCount: 2 });
assert.deepEqual(layerPage(page, overview).items.map(item => item.id), ["ungrouped"]);
assert.equal(overview.has("unpublished"), false);
const entry = (id, source, target, fields = {}) =>
  ({ id, source, target, kind: "requires", origin: "declared", drawn: true, ...fields });
const edges = [
  entry("internal", "a", "b", { count: 42, aggregate: true }),
  entry("first", "a", "c"), entry("second", "b", "c"), entry("reverse", "c", "a"),
  entry("not-drawn", "a", "c", { drawn: false, reason: "Source is outside" }),
  entry("off-page", "a", "absent"),
  entry("observed", "a", "c", { kind: "import", origin: "observed_static" }),
  entry("runtime", "a", "c", { kind: "import", origin: "runtime_observed" }),
  entry("boundary-one", "a", "u"), entry("boundary-two", "b", "v"),
  entry("no-owner", "a", "w"),
];
const entries = pageItems(page);
const ids = new Set(entries.keys());
const declared = selectRelations(edges, "declared", ids);
const imports = selectRelations(edges, "imports", ids);
const sourceEdges = [...declared.drawn, ...imports.drawn];
const large = bundleRelations(entries, page, sourceEdges, new Set(overview.keys()));
assert.deepEqual(large.lines.map(({ source, target, relations }) =>
  [source.id, target.id, relations.map(edge => edge.id)]), [
  ["Collector", "Model", ["first", "second"]],
  ["Model", "Collector", ["reverse"]],
  ["Collector", "outside-layer", ["boundary-one", "boundary-two"]],
  ["Collector", "w", ["no-owner"]],
  ["Collector", "Model", ["observed"]],
  ["Collector", "Model", ["runtime"]],
]);
assert.equal(large.lines[0].relations[0], edges[1]);
assert.equal(large.lines[0].relations[1], edges[2]);
assert.equal(large.stubs[0], owner);
assert.equal(large.stubs[1], w);
const [internal] = large.internal.get("Collector");
assert.equal(internal.source, internal.target);
assert.equal(internal.relations[0], edges[0]);
assert.deepEqual([...declared.undrawnReasons], [["Source is outside", 1]]);
assert.equal(declared.notDrawn.missingEndpoint, 1);

const parallel = entry("parallel", "a", "c");
const small = bundleRelations(entries, page, [...declared.drawn, parallel], new Set());
assert.equal(small.lines[0].source.id, "a");
assert.equal(small.lines[0].target.id, "b");
assert.deepEqual(small.lines[1].relations.map(edge => edge.id), ["first", "parallel"]);
assert.equal(small.internal.size, 0);
assert.deepEqual(small.stubs.map(item => item.id), ["u", "v", "w"]);
"""
    )


def test_local_import_pair_keeps_both_evidence_kinds() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import {
  bundleRelations, selectRelations,
} from "./src/archkeel/cli/assets/whiteboard/relations.js";

const edge = (id, kind, fields = {}) => ({
  id, kind, source: "a", target: "b", origin: "observed_static",
  drawn: true, scope_class: "internal", aggregate_id: id, ...fields,
});
const module = edge("modules", "import", { count: 25 });
const bindings = edge("bindings", "import_site", { count: 19 });
const reverse = edge("reverse", "import_site", { source: "b", target: "a" });
const outside = edge("outside", "import_site", { scope_class: "boundary" });
const lone = edge("lone", "import", { target: "c" });
const declared = edge("declared", "requires", { origin: "declared" });
const unknown = edge("unknown", "import_site", { drawn: false });
const kinds = [module, bindings, reverse, outside, lone, declared, unknown];
for (const [source, target] of [["component", "component"], ["module", "directory"]]) {
  const items = [{ id: "a", kind: source }, { id: "b", kind: target }, { id: "c", kind: target }];
  const entries = new Map(items.map(item => [item.id, item]));
  const page = { parent: "part", items, groups: [], stubs: [] };
  const imports = selectRelations(kinds, "imports", new Set(entries.keys())).drawn;
  const { lines } = bundleRelations(entries, page, imports, new Set());
  assert.deepEqual(lines.map(x => x.relations), [
    [module, bindings], [reverse], [outside], [lone],
  ]);
}
"""
    )


def test_whiteboard_descendants_gating_errors_and_truncated_counts(tmp_path: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    esbuild = root / "src/studio/node_modules/.bin/esbuild"
    if not esbuild.exists():
        # Match test_studio_validator_baseline.py; "node_modules" triggers oracle_guard's regex.
        pytest.skip("the Studio packages are not installed")
    entry = tmp_path / "check_whiteboard.tsx"
    bundle = tmp_path / "check_whiteboard.cjs"
    entry.write_text(
        r"""
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Whiteboard } from "__WB__";
import { StructureInventory } from "__INV__";

globalThis.matchMedia ??= () => ({ matches: false });

const emptyCounts = {
  internal: { drawn: 0, underlying: 0, not_drawn: 0 },
  boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
  external: { drawn: 0, underlying: 0, not_drawn: 0 },
  untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
};

function makeResponse(owner, items, overrides = {}) {
  return {
    snapshot: "snap-1",
    parent: owner.id,
    items,
    groups: [],
    stubs: [],
    edges: [],
    scope_chain: [owner],
    scope_counts: emptyCounts,
    scope_complete: true,
    scope_truncated: false,
    next_cursor: null,
    ...overrides,
  };
}

const noop = () => {};
function renderWb(response, extra = {}) {
  return renderToStaticMarkup(createElement(Whiteboard, {
    response,
    artifact: "verification",
    facet: "structure",
    selectedId: null,
    edge: null,
    bundle: null,
    entity: null,
    levels: null,
    positions: new Map(),
    onSelect: noop,
    onSelectEntity: noop,
    onOpen: noop,
    onSelectEdge: noop,
    onSelectBundle: noop,
    onMove: noop,
    ...extra,
  }));
}

// (a) Opening a module, directory, or layer while depth="descendants" must render contents,
// never trapping the user in "All descendants" or "Loading descendant components…".
for (const [kind, item, presentation] of [
  [
    "module",
    { id: "definition:fn", name: "do_work", kind: "function", module: "mod:a" },
    undefined,
  ],
  [
    "directory",
    { id: "module:a.py", name: "a.py", kind: "module", path: "src/a.py" },
    { mode: "list", change: noop },
  ],
  ["layer", { id: "component:x", name: "X", kind: "component" }, { mode: "list", change: noop }],
]) {
  const owner = { id: `${kind}:owner`, name: "Owner", kind };
  const html = renderWb(makeResponse(owner, [item]), {
    depth: "descendants",
    descendants: { status: "ready", items: [] },
    presentation,
  });
  assert.doesNotMatch(html, /All descendants/);
  assert.doesNotMatch(html, /Loading descendant components/);
  assert.match(html, new RegExp(item.name));
}

// (b) Clicking Modules (N) on a mixed component shows its module list/diagram in descendants depth.
const adapter = {
  id: "component:adapter",
  name: "Adapter",
  kind: "component",
  direct_module_count: 1,
  module_count: 4,
  direct_child_count: 2,
};
const adapterMod = {
  id: "module:adapter",
  name: "app.adapter",
  kind: "module",
  path: "app/adapter.py",
};
const modulesDiagramHtml = renderWb(makeResponse(adapter, [adapterMod]), {
  depth: "descendants",
  descendants: { status: "ready", items: [] },
  levels: { kind: "component", modules: 1, components: 2, files: true, showFiles: noop },
});
assert.doesNotMatch(modulesDiagramHtml, /All descendants/);
assert.match(modulesDiagramHtml, /ak-map-content/);
const modulesTabHtml = renderWb(makeResponse(adapter, [adapterMod]), {
  depth: "descendants",
  descendants: { status: "ready", items: [] },
  levels: { kind: "component", modules: 1, components: 2, files: true, showFiles: noop },
  presentation: { mode: "list", change: noop },
});
assert.doesNotMatch(modulesTabHtml, /All descendants/);
assert.match(modulesTabHtml, /adapter\.py/);

// (c) Descendants error renders the error alert and Retry button instead of infinite loading.
const errorHtml = renderWb(makeResponse(adapter, []), {
  depth: "descendants",
  descendants: { status: "error", error: "Tree load failed", retry: noop },
});
assert.match(errorHtml, /role="alert"/);
assert.match(errorHtml, /Tree load failed/);
assert.match(errorHtml, />Retry</);
assert.doesNotMatch(errorHtml, /Loading descendant components/);

// (d) Truncated coverage annotates Subcomponents (N shown) and StructureInventory summary.
const truncatedResp = makeResponse(adapter, [adapterMod], {
  scope_complete: true,
  scope_truncated: false,
  coverage: { truncated: true },
});
const truncatedWbHtml = renderWb(truncatedResp, {
  levels: { kind: "component", modules: 1, components: 1, files: false, showFiles: noop },
});
assert.match(truncatedWbHtml, /Subcomponents \(1 shown\)/);
const invHtml = renderToStaticMarkup(createElement(StructureInventory, {
  response: truncatedResp,
  selectedId: null,
  cards: false,
  observed: false,
  onOpen: noop,
  onSelect: noop,
}));
assert.match(invHtml, /1 shown · 1 direct · 4 in subtree/);

// (e) A module-only component (levels: null) preserves the same presentation in Direct and
// All descendants depth, while a truly empty component still reports no descendant components.
const leafComponent = {
  id: "component:leaf",
  name: "Leaf",
  kind: "component",
  direct_module_count: 1,
  module_count: 1,
  direct_child_count: 0,
};
const leafMod = {
  id: "module:leaf",
  name: "app.leaf",
  kind: "module",
  path: "app/leaf.py",
};
const leafResp = makeResponse(leafComponent, [leafMod]);
for (const extra of [{}, { presentation: { mode: "list", change: noop } }]) {
  const directHtml = renderWb(leafResp, { depth: "direct", ...extra });
  const descHtml = renderWb(leafResp, {
    depth: "descendants",
    descendants: { status: "ready", items: [] },
    ...extra,
  });
  const loadingHtml = renderWb(leafResp, {
    depth: "descendants",
    descendants: { status: "loading" },
    ...extra,
  });
  assert.equal(descHtml, directHtml);
  assert.equal(loadingHtml, directHtml);
  assert.doesNotMatch(descHtml, /All descendants/);
  assert.doesNotMatch(descHtml, /No descendant components in this scope/);
  assert.doesNotMatch(loadingHtml, /Loading descendant components/);
  assert.match(descHtml, extra.presentation ? /leaf\.py/ : /ak-map-content/);
}
const emptyComponent = {
  id: "component:empty",
  name: "Empty",
  kind: "component",
  direct_module_count: 0,
  module_count: 0,
  direct_child_count: 0,
};
const emptyDescHtml = renderWb(makeResponse(emptyComponent, []), {
  depth: "descendants",
  descendants: { status: "ready", items: [] },
});
assert.match(emptyDescHtml, /No descendant components in this scope\./);

// (f) Relationship facets remain on the map/evidence stage when depth="descendants";
// only the structure facet renders the descendant components inventory.
const childComponent = {
  id: "component:child",
  name: "Child",
  kind: "component",
  parent: adapter.id,
};
const mixedResp = makeResponse(adapter, [childComponent], {
  edges: [
    {
      id: "edge:req-1",
      source: adapter.id,
      target: childComponent.id,
      kind: "requires",
      origin: "declared",
      resolution: "declared",
      drawn: true,
      scope_class: "internal",
    },
  ],
});
const structureDescHtml = renderWb(mixedResp, {
  facet: "structure",
  depth: "descendants",
  descendants: { status: "ready", items: [childComponent] },
});
assert.match(structureDescHtml, /All descendants \(1\)/);
for (const facet of ["declared", "imports", "calls"]) {
  const relDescHtml = renderWb(mixedResp, {
    facet,
    depth: "descendants",
    descendants: { status: "ready", items: [childComponent] },
  });
  assert.doesNotMatch(relDescHtml, /All descendants/);
  assert.doesNotMatch(relDescHtml, /Loading descendant components/);
  assert.match(relDescHtml, /ak-wb-stage/);
}
""".replace("__WB__", str(root / "src/studio/src/whiteboard/index.tsx")).replace(
            "__INV__", str(root / "src/studio/src/whiteboard/StructureInventory.tsx")
        ),
        encoding="utf-8",
    )
    import os

    env = os.environ | {"NODE_PATH": str(root / "src/studio/node_modules")}
    subprocess.run(
        [
            str(esbuild),
            str(entry),
            "--bundle",
            "--platform=node",
            "--format=cjs",
            "--loader:.css=empty",
            f"--outfile={bundle}",
        ],
        check=True,
        env=env,
        timeout=30,
    )
    subprocess.run(["node", str(bundle)], cwd=root, check=True, timeout=30)
