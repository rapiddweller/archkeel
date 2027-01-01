import assert from "node:assert/strict";
import { test } from "node:test";
import type { MapEdge, MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  compareNullableMetric, defaultSortDirection, extractItemMetrics, formatMetricBadge, sortInventoryItems,
} from "../../src/studio/src/whiteboard/list-sort.js";
import {
  applyRelationshipFilters, availableEvidenceKinds, diagnoseEmptyState, emptyFacetInfo, hasMultiHopEvidence,
} from "../../src/studio/src/whiteboard/relations.js";

const emptyCounts: MapResponse["scope_counts"] = {
  internal: { drawn: 0, underlying: 0, not_drawn: 0 },
  boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
  external: { drawn: 0, underlying: 0, not_drawn: 0 },
  untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
};

function makeItem(id: string, overrides: Partial<StudioItem> = {}): StudioItem {
  return { id, name: id, kind: "module", path: `src/${id}.py`, ...overrides };
}

function makeEdge(id: string, overrides: Partial<MapEdge> = {}): MapEdge {
  return {
    id,
    source: "a",
    target: "b",
    kind: "import_site",
    resolution: "local",
    scope_class: "internal",
    origin: "observed_static",
    drawn: true,
    ...overrides,
  };
}

function makePage(overrides: Partial<MapResponse> = {}): MapResponse {
  return {
    snapshot: "snap-1",
    parent: "component:api",
    view: "contents",
    items: [makeItem("a"), makeItem("b")],
    groups: [],
    scope_chain: [
      { id: "system", name: "System", kind: "system" },
      { id: "component:api", name: "api", kind: "component" },
    ],
    stubs: [],
    edges: [],
    scope_counts: emptyCounts,
    next_cursor: null,
    total: 2,
    group_total: 0,
    stub_total: 0,
    edge_total: 0,
    scope_complete: true,
    coverage: { complete: true, truncated: false, observed_only: false },
    module_overview: false,
    module_total: 2,
    ...overrides,
  };
}

test("compareNullableMetric sorts undefined, null, and NaN last in both asc and desc", () => {
  for (const direction of ["asc", "desc"] as const) {
    assert.equal(compareNullableMetric(null, 0, direction), 1);
    assert.equal(compareNullableMetric(undefined, 0, direction), 1);
    assert.equal(compareNullableMetric(Number.NaN, 0, direction), 1);
    assert.equal(compareNullableMetric(0, null, direction), -1);
    assert.equal(compareNullableMetric(0, undefined, direction), -1);
    assert.equal(compareNullableMetric(null, undefined, direction), 0);
  }
  assert.equal(compareNullableMetric(5, 20, "asc") < 0, true);
  assert.equal(compareNullableMetric(5, 20, "desc") > 0, true);
  assert.equal(defaultSortDirection("name"), "asc");
  assert.equal(defaultSortDirection("lines"), "desc");
  assert.equal(defaultSortDirection("violations"), "desc");
});

test("hotspot sorting never coerces unavailable line or violation counts to zero", () => {
  const zeroLines = makeItem("zero", { physical_lines: { count: 0, level: "normal", lower_bound: false } });
  const highLines = makeItem("big", { physical_lines: { count: 420, level: "high", lower_bound: true } });
  const midLines = makeItem("mid", { physical_lines: { count: 80, level: "normal", lower_bound: false } });
  const unknownLines = makeItem("unknown"); // physical_lines omitted -> unavailable, NOT 0
  const unmeasuredComp = makeItem("comp", { kind: "component", path: null, direct_module_count: null });
  const items = [unknownLines, zeroLines, unmeasuredComp, highLines, midLines];

  const metrics = extractItemMetrics(items, {
    edges: [
      makeEdge("e1", { source: "big", target: "mid", count: 3 }),
      makeEdge("e2", { source: "mid", target: "zero", count: 1 }),
    ],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    verdict: "FAIL",
    violatingPairs: new Set(["big\u0000mid"]),
  });

  // Lines descending: big (420) -> mid (80) -> zero (0) -> comp & unknown (unavailable, sorted last by name)
  const descLines = sortInventoryItems(items, "lines", "desc", metrics);
  assert.deepEqual(descLines.map(item => item.id), ["big", "mid", "zero", "comp", "unknown"]);

  // Lines ascending: zero (0) -> mid (80) -> big (420) -> comp & unknown STILL LAST (never treated as 0!)
  const ascLines = sortInventoryItems(items, "lines", "asc", metrics);
  assert.deepEqual(ascLines.map(item => item.id), ["zero", "mid", "big", "comp", "unknown"]);

  // Unavailable metric explicitly marked unavailable with null value
  assert.equal(metrics.get("unknown")?.lines.value, null);
  assert.equal(metrics.get("unknown")?.lines.availability, "unavailable");
  assert.equal(metrics.get("comp")?.lines.value, null);
  assert.equal(metrics.get("comp")?.lines.availability, "unavailable");

  // Incoming & outgoing counts sort numerically with exact edge weights
  const descOut = sortInventoryItems(items, "outgoing", "desc", metrics);
  assert.equal(descOut[0].id, "big");
  assert.equal(descOut[1].id, "mid");
  assert.equal(metrics.get("big")?.outgoing.value, 3);
  assert.equal(metrics.get("mid")?.incoming.value, 3);

  // Violations: big and mid appear in violatingPairs (lower_bound = true);
  // others are unavailable under verdict=FAIL (NOT coerced to 0!) and sort last in both directions.
  const descViol = sortInventoryItems(items, "violations", "desc", metrics);
  assert.deepEqual(descViol.slice(0, 2).map(item => item.id), ["big", "mid"]);
  assert.equal(metrics.get("big")?.violations.value, 1);
  assert.equal(metrics.get("big")?.violations.availability, "lower_bound");
  assert.equal(metrics.get("zero")?.violations.value, null);
  assert.equal(metrics.get("zero")?.violations.availability, "unavailable");
  const ascViol = sortInventoryItems(items, "violations", "asc", metrics);
  assert.deepEqual(ascViol.slice(0, 2).map(item => item.id), ["big", "mid"]);

  // Architectural indicators vs binding violations stay clearly distinguishable in badge formatting
  const lineBadge = formatMetricBadge(metrics.get("big")!.lines);
  assert.equal(lineBadge.classification, "indicator");
  assert.equal(lineBadge.kindLabel, "Indicator");
  assert.match(lineBadge.text, /≥420 lines/);
  assert.match(lineBadge.text, /high/);
  assert.match(lineBadge.text, /lower bound/);

  const violBadge = formatMetricBadge(metrics.get("big")!.violations);
  assert.equal(violBadge.classification, "violation");
  assert.equal(violBadge.kindLabel, "Binding");
  assert.match(violBadge.text, /^Binding: ≥1 violating pair/);

  const unavailableViolBadge = formatMetricBadge(metrics.get("zero")!.violations);
  assert.equal(unavailableViolBadge.unavailable, true);
  assert.equal(unavailableViolBadge.text, "Binding: Unavailable");
});

test("verification PASS verdict reports proven zero violations, while discovery marks violations unavailable", () => {
  const item = makeItem("a");
  const passMetrics = extractItemMetrics([item], {
    edges: [],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    verdict: "PASS",
  });
  assert.equal(passMetrics.get("a")?.violations.value, 0);
  assert.equal(passMetrics.get("a")?.violations.availability, "measured");

  const discoveryMetrics = extractItemMetrics([item], {
    edges: [],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
  });
  assert.equal(discoveryMetrics.get("a")?.violations.value, null);
  assert.equal(discoveryMetrics.get("a")?.violations.availability, "unavailable");
});

test("target artifact marks observed incoming/outgoing unavailable when filtered to observed kinds", () => {
  const item = makeItem("a");
  const targetMetrics = extractItemMetrics([item], {
    edges: [],
    artifact: "target",
    activeKinds: new Set(["import_site"]),
  });
  assert.equal(targetMetrics.get("a")?.incoming.value, null);
  assert.equal(targetMetrics.get("a")?.outgoing.value, null);
});

test("filter composition keeps imports and calls distinct and reports exact hidden counts", () => {
  const edges: MapEdge[] = [
    makeEdge("imp-int", { source: "a", target: "b", kind: "import_site", scope_class: "internal" }),
    makeEdge("imp-ext", { source: "a", target: "ext", kind: "import", scope_class: "external" }),
    makeEdge("call-in", { source: "c", target: "a", kind: "call", scope_class: "boundary" }),
    makeEdge("call-out", { source: "a", target: "b", kind: "source_call", scope_class: "internal" }),
  ];

  assert.deepEqual(availableEvidenceKinds(edges, true, true), ["imports", "calls"]);
  assert.deepEqual(availableEvidenceKinds(edges, false, false), []);
  assert.equal(hasMultiHopEvidence({ edges }), false);
  assert.equal(hasMultiHopEvidence({ edges: [{ ...edges[0], hops: 2 } as MapEdge] }), true);

  // Only imports + internal + outgoing from "a"
  const composed = applyRelationshipFilters(edges, {
    direction: "out",
    kinds: new Set(["imports"]),
    distance: "direct",
    boundary: "internal",
  }, "a");
  assert.deepEqual(composed.visible.map(edge => edge.id), ["imp-int"]);
  assert.equal(composed.hiddenByKind, 2);
  assert.equal(composed.hiddenByBoundary, 1);
  assert.equal(composed.hiddenByDirection, 0);
  assert.equal(composed.hiddenTotal, 3);

  // Only calls + incoming to "a" + crossing/external
  const incomingCalls = applyRelationshipFilters(edges, {
    direction: "in",
    kinds: new Set(["calls"]),
    distance: "direct",
    boundary: "crossing",
  }, "a");
  assert.deepEqual(incomingCalls.visible.map(edge => edge.id), ["call-in"]);
  assert.equal(incomingCalls.hiddenByKind, 2);
  assert.equal(incomingCalls.hiddenByBoundary, 1);
  assert.equal(incomingCalls.hiddenByDirection, 0);
});

test("diagnoseEmptyState distinguishes all eight empty-state reasons with continuation actions", () => {
  // 1. Hidden by active filters (with hidden count + reset + show external)
  const filtered = diagnoseEmptyState({
    facet: "imports",
    response: makePage(),
    hasScan: true,
    hiddenByFilters: 4,
    activeFilterLabels: ["Boundary: Internal only"],
    boundaryFilter: "internal",
  });
  assert.equal(filtered.reason, "filtered_out");
  assert.equal(filtered.hiddenCount, 4);
  assert.match(filtered.detail, /4 relationships hidden/);
  assert.deepEqual(filtered.actions.map(a => a.kind), ["reset_filters", "show_external"]);

  // 2. Unavailable analysis (no scan on target; observed-only discovery for declared)
  const noScan = diagnoseEmptyState({ facet: "calls", response: makePage(), hasScan: false });
  assert.equal(noScan.reason, "unavailable_analysis");
  const noContract = diagnoseEmptyState({
    facet: "declared",
    response: makePage({ coverage: { complete: true, truncated: false, observed_only: true } }),
    hasScan: true,
  });
  assert.equal(noContract.reason, "unavailable_analysis");

  // 3. Unloaded / truncated results (with load_remaining + open_parent)
  const unloaded = diagnoseEmptyState({
    facet: "imports",
    response: makePage({ scope_complete: false, next_cursor: "cursor:20" }),
    hasScan: true,
    canLoadMore: true,
  });
  assert.equal(unloaded.reason, "unloaded_results");
  assert.deepEqual(unloaded.actions.map(a => a.kind), ["load_remaining", "open_parent"]);

  // 4. Missing diagram endpoint
  const missingEnd = diagnoseEmptyState({
    facet: "imports",
    response: makePage(),
    hasScan: true,
    missingEndpointCount: 2,
  });
  assert.equal(missingEnd.reason, "missing_endpoint");
  assert.match(missingEnd.detail, /2 relationships/);
  assert.deepEqual(missingEnd.actions.map(a => a.kind), ["open_parent", "inspect_evidence"]);

  // 5. External-only targets
  const externalOnly = diagnoseEmptyState({
    facet: "imports",
    response: makePage({
      edges: [makeEdge("ext-1", { scope_class: "external", drawn: false, count: 5 })],
    }),
    hasScan: true,
    boundaryFilter: "internal",
  });
  assert.equal(externalOnly.reason, "external_only");
  assert.match(externalOnly.detail, /5 external or boundary/);
  assert.deepEqual(externalOnly.actions.map(a => a.kind), ["show_external", "open_parent", "inspect_evidence"]);

  // 6. Unresolved evidence
  const unresolved = diagnoseEmptyState({
    facet: "calls",
    response: makePage({
      edges: [makeEdge("unres-1", { kind: "call", target: null, scope_class: "untargeted", resolution: "unresolved", drawn: false, count: 3 })],
    }),
    hasScan: true,
  });
  assert.equal(unresolved.reason, "unresolved_evidence");
  assert.match(unresolved.detail, /3 recorded sites/);
  assert.equal(unresolved.actions[0].kind, "inspect_evidence");

  // 7. Excluded tests
  const excludedTests = diagnoseEmptyState({
    facet: "imports",
    response: makePage(),
    hasScan: true,
    hideTests: true,
  });
  assert.equal(excludedTests.reason, "excluded_tests");
  assert.equal(excludedTests.actions[0].kind, "include_tests");

  // 8. Zero observed relationships (complete, unfiltered, tests included)
  const zero = diagnoseEmptyState({
    facet: "imports",
    response: makePage(),
    hasScan: true,
    hideTests: false,
  });
  assert.equal(zero.reason, "zero_observed");
  assert.deepEqual(zero.actions.map(a => a.kind), ["open_parent"]);

  // Backward compatibility of M3-B emptyFacetInfo 5-argument signature
  assert.equal(emptyFacetInfo("imports", makePage(), true, 0, 0)?.reason, "no local edges");
});
