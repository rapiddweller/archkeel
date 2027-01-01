import assert from "node:assert/strict";
import { test } from "node:test";
import type { MapEdge, MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  compareNullableMetric, defaultSortDirection, extractItemMetrics, formatMetricBadge, sortInventoryItems,
} from "../../src/studio/src/whiteboard/list-sort.js";
import { drawableEndpointIds, emptyFacetInfo, selectRelations } from "../../src/studio/src/whiteboard/relations.js";
import {
  applyRelationshipFilters, availableEvidenceKinds, canLoadMoreDiscovery, diagnoseEmptyState, hasMultiHopEvidence,
} from "../../src/studio/src/whiteboard/scope-filters.js";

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
    coverage: { complete: true, truncated: false, observed_only: false, call_coverage_partial: false },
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
      makeEdge("e1", { source: "big", target: "mid", kind: "requires", resolution: "declared", origin: "declared_contract", count: 3 }),
      makeEdge("e2", { source: "mid", target: "zero", kind: "requires", resolution: "declared", origin: "declared_contract", count: 1 }),
    ],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["requires"]),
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

test("verification never derives per-item zero violations from run-level PASS; explicit zero and discovery stay distinct", () => {
  const selected = makeItem("selected");
  const unselected = makeItem("unselected");
  const pairHit = makeItem("pair-hit");
  const explicitZero = makeItem("explicit-zero");

  // Even on a complete verification snapshot (e.g. run-level PASS), items without published
  // per-item violation counts stay unavailable (never coerced to measured 0).
  const verifMetrics = extractItemMetrics([selected, unselected, pairHit, explicitZero], {
    edges: [],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    violatingPairs: new Set(["pair-hit\u0000other"]),
    violationCounts: new Map([["explicit-zero", { count: 0, lowerBound: false }]]),
  });
  assert.equal(verifMetrics.get("selected")?.violations.value, null);
  assert.equal(verifMetrics.get("selected")?.violations.availability, "unavailable");
  assert.equal(verifMetrics.get("unselected")?.violations.value, null);
  assert.equal(verifMetrics.get("unselected")?.violations.availability, "unavailable");
  assert.equal(verifMetrics.get("pair-hit")?.violations.value, 1);
  assert.equal(verifMetrics.get("pair-hit")?.violations.availability, "lower_bound");
  assert.equal(verifMetrics.get("explicit-zero")?.violations.value, 0);
  assert.equal(verifMetrics.get("explicit-zero")?.violations.availability, "measured");

  const discoveryMetrics = extractItemMetrics([selected], {
    edges: [],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
  });
  assert.equal(discoveryMetrics.get("selected")?.violations.value, null);
  assert.equal(discoveryMetrics.get("selected")?.violations.availability, "unavailable");
});

test("target artifact marks observed incoming/outgoing unavailable while keeping declared/interfaces working", () => {
  const itemA = makeItem("a", { kind: "component", path: null });
  const itemB = makeItem("b", { kind: "component", path: null });
  const targetObserved = extractItemMetrics([itemA], {
    edges: [],
    artifact: "target",
    activeKinds: new Set(["import_site"]),
  });
  assert.equal(targetObserved.get("a")?.incoming.value, null);
  assert.equal(targetObserved.get("a")?.incoming.note, "No source scan");
  assert.equal(targetObserved.get("a")?.outgoing.value, null);
  assert.equal(targetObserved.get("a")?.outgoing.note, "No source scan");

  const targetCalls = extractItemMetrics([itemA], {
    edges: [],
    artifact: "target",
    activeKinds: new Set(["call", "source_call"]),
  });
  assert.equal(targetCalls.get("a")?.incoming.note, "No source scan");
  assert.equal(targetCalls.get("a")?.outgoing.note, "No source scan");

  const targetDeclared = extractItemMetrics([itemA, itemB], {
    edges: [makeEdge("req-1", { source: "a", target: "b", kind: "requires", resolution: "declared", origin: "declared_contract", count: 2 })],
    artifact: "target",
    scopeComplete: true,
    coverageComplete: true,
  });
  assert.equal(targetDeclared.get("a")?.outgoing.value, 2);
  assert.equal(targetDeclared.get("a")?.outgoing.availability, "measured");
  assert.equal(targetDeclared.get("b")?.incoming.value, 2);
  assert.equal(targetDeclared.get("b")?.incoming.availability, "measured");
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

test("applyRelationshipFilters baselines active facet kinds so cross-facet edges are never counted hidden", () => {
  const edges: MapEdge[] = [
    makeEdge("imp-1", { source: "a", target: "b", kind: "import_site", scope_class: "internal" }),
    makeEdge("imp-2", { source: "b", target: "a", kind: "import_site", scope_class: "internal" }),
    makeEdge("req-1", { source: "a", target: "b", kind: "requires", scope_class: "internal", origin: "declared_contract" }),
  ];

  // Unfiltered "calls" facet with 0 calls and 3 edges in other facets reports 0 hidden.
  const callsUnfiltered = applyRelationshipFilters(edges, {
    direction: "all",
    kinds: new Set(["calls"]),
    baselineKinds: new Set(["calls"]),
    distance: "direct",
    boundary: "all",
  }, null);
  assert.equal(callsUnfiltered.visible.length, 0);
  assert.equal(callsUnfiltered.totalInScope, 0);
  assert.equal(callsUnfiltered.hiddenByKind, 0);
  assert.equal(callsUnfiltered.hiddenTotal, 0);
  assert.deepEqual(callsUnfiltered.activeFilters, []);

  // Boundary filter on "imports" counts only hidden imports, not the unrelated "requires" edge.
  const importsBoundary = applyRelationshipFilters(edges, {
    direction: "all",
    kinds: new Set(["imports"]),
    baselineKinds: new Set(["imports"]),
    distance: "direct",
    boundary: "crossing",
  }, null);
  assert.equal(importsBoundary.visible.length, 0);
  assert.equal(importsBoundary.hiddenByKind, 0);
  assert.equal(importsBoundary.hiddenByBoundary, 2);
  assert.equal(importsBoundary.hiddenTotal, 2);
});

test("diagnoseEmptyState never masks unavailable analysis or incomplete coverage with false completeness", () => {
  // Missing source scan wins even if hiddenByFilters > 0.
  const noScan = diagnoseEmptyState({
    facet: "calls",
    response: makePage({ edges: [makeEdge("imp-1")] }),
    hasScan: false,
    hiddenByFilters: 3,
  });
  assert.equal(noScan.reason, "unavailable_analysis");

  // coverage.complete === false must NEVER claim zero_observed.
  const incompleteCov = diagnoseEmptyState({
    facet: "structure",
    mode: "items",
    response: makePage({
      items: [],
      edges: [],
      scope_complete: true,
      scope_truncated: false,
      coverage: { complete: false, truncated: false, observed_only: false, gaps: ["parser timeout"] },
    }),
    hasScan: true,
  });
  assert.equal(incompleteCov.reason, "unloaded_results");
  assert.doesNotMatch(incompleteCov.detail, /complete snapshot/i);

  // coverage === null must NEVER claim zero_observed.
  const nullCov = diagnoseEmptyState({
    facet: "structure",
    mode: "items",
    response: makePage({ items: [], edges: [], scope_complete: true, coverage: null }),
    hasScan: true,
    hideTests: true,
  });
  assert.equal(nullCov.reason, "unloaded_results");
  assert.ok(nullCov.actions.some(action => action.kind === "include_tests"));

  // Partial call coverage must not claim proven zero calls.
  const partialCalls = diagnoseEmptyState({
    facet: "calls",
    response: makePage({
      edges: [],
      coverage: { complete: true, truncated: false, observed_only: false, call_coverage_partial: true },
    }),
    hasScan: true,
  });
  assert.equal(partialCalls.reason, "unloaded_results");

  // Omitted call_coverage_partial (undefined) must fail closed on calls facet (never zero_observed).
  const omittedCalls = diagnoseEmptyState({
    facet: "calls",
    response: makePage({
      edges: [],
      coverage: { complete: true, truncated: false, observed_only: false },
    }),
    hasScan: true,
    hideTests: false,
  });
  assert.equal(omittedCalls.reason, "unloaded_results");

  // Single-facet diagnosis ignores all-facet scope_counts from other facets when call coverage is complete (false).
  const callsWithExternalImports = diagnoseEmptyState({
    facet: "calls",
    response: makePage({
      edges: [makeEdge("imp-ext", { kind: "import_site", scope_class: "external", drawn: false, count: 4 })],
      coverage: { complete: true, truncated: false, observed_only: false, call_coverage_partial: false },
      scope_counts: {
        ...emptyCounts,
        external: { drawn: 0, underlying: 4, not_drawn: 4 },
        untargeted: { drawn: 0, underlying: 2, not_drawn: 2 },
      },
    }),
    hasScan: true,
    hideTests: false,
  });
  assert.equal(callsWithExternalImports.reason, "zero_observed");

  // inspect_evidence attaches the real edge target and is omitted when neither edge nor owner exists.
  const unresEdge = makeEdge("u-1", { kind: "call", target: null, scope_class: "untargeted", resolution: "unresolved", drawn: false });
  const unresDiag = diagnoseEmptyState({
    facet: "calls",
    response: makePage({ edges: [unresEdge] }),
    hasScan: true,
  });
  const inspectAction = unresDiag.actions.find(action => action.kind === "inspect_evidence");
  assert.equal(inspectAction?.edge?.id, "u-1");

  const noTargetMissing = diagnoseEmptyState({
    facet: "imports",
    response: makePage({ scope_chain: [], edges: [] }),
    hasScan: true,
    missingEndpointCount: 1,
  });
  assert.equal(noTargetMissing.actions.some(action => action.kind === "inspect_evidence"), false);
});

test("extractItemMetrics marks null coverageComplete as lower_bound and deduplicates overlapping local imports", () => {
  const items = [makeItem("a"), makeItem("b")];
  const metrics = extractItemMetrics(items, {
    edges: [
      makeEdge("imp-mod", { source: "a", target: "b", kind: "import", count: 1 }),
      makeEdge("imp-sites", { source: "a", target: "b", kind: "import_site", count: 3 }),
    ],
    artifact: "discovery",
    scopeComplete: true,
    coverageComplete: null,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "internal",
  });
  assert.equal(metrics.get("a")?.outgoing.value, 3);
  assert.equal(metrics.get("b")?.incoming.value, 3);
  assert.equal(metrics.get("a")?.outgoing.availability, "lower_bound");
  assert.equal(metrics.get("b")?.incoming.availability, "lower_bound");
});

test("extractItemMetrics preserves import_targets for external-only modules consistently with local-import controls", () => {
  const extComplete = makeItem("ext", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
  });
  const localComplete = makeItem("local", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
  });
  const helperComplete = makeItem("helper", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const localEdge = makeEdge("imp-local", {
    source: "local",
    target: "helper",
    kind: "import_site",
    resolution: "local",
    count: 1,
  });

  const importsOnly = new Set(["import", "import_site"] as const);

  // External-only module alone with empty projected edges under imports-only MUST NOT become measured 0 out.
  const extOnlyComplete = extractItemMetrics([extComplete], {
    edges: [],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: importsOnly,
  });
  assert.equal(extOnlyComplete.get("ext")?.outgoing.value, 1);
  assert.equal(extOnlyComplete.get("ext")?.outgoing.availability, "measured");
  assert.equal(extOnlyComplete.get("ext")?.outgoing.unit, "import target");

  // External-only module alongside a local-import control under imports-only uses the same unit and value.
  const pairedComplete = extractItemMetrics([extComplete, localComplete, helperComplete], {
    edges: [localEdge],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: importsOnly,
  });
  assert.equal(pairedComplete.get("ext")?.outgoing.value, 1);
  assert.equal(pairedComplete.get("ext")?.outgoing.availability, "measured");
  assert.equal(pairedComplete.get("ext")?.outgoing.unit, "import target");
  assert.equal(pairedComplete.get("local")?.outgoing.value, 1);
  assert.equal(pairedComplete.get("local")?.outgoing.availability, "measured");
  assert.equal(pairedComplete.get("local")?.outgoing.unit, "import target");
  assert.equal(pairedComplete.get("helper")?.outgoing.value, 0);
  assert.equal(pairedComplete.get("helper")?.outgoing.unit, "import targets");

  // Same comparison under incomplete coverage keeps the exact same counting unit with lower_bound availability.
  const extIncomplete = makeItem("ext", {
    import_targets: { count: 1, level: "unknown", lower_bound: true },
  });
  const localIncomplete = makeItem("local", {
    import_targets: { count: 1, level: "unknown", lower_bound: true },
  });
  const extOnlyIncomplete = extractItemMetrics([extIncomplete], {
    edges: [],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: false,
    activeKinds: importsOnly,
  });
  assert.equal(extOnlyIncomplete.get("ext")?.outgoing.value, 1);
  assert.equal(extOnlyIncomplete.get("ext")?.outgoing.availability, "lower_bound");
  assert.equal(extOnlyIncomplete.get("ext")?.outgoing.unit, "import targets");

  const pairedIncomplete = extractItemMetrics([extIncomplete, localIncomplete], {
    edges: [localEdge],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: false,
    activeKinds: importsOnly,
  });
  assert.equal(pairedIncomplete.get("ext")?.outgoing.value, 1);
  assert.equal(pairedIncomplete.get("ext")?.outgoing.availability, "lower_bound");
  assert.equal(pairedIncomplete.get("ext")?.outgoing.unit, "import targets");
  assert.equal(pairedIncomplete.get("local")?.outgoing.value, 1);
  assert.equal(pairedIncomplete.get("local")?.outgoing.availability, "lower_bound");
  assert.equal(pairedIncomplete.get("local")?.outgoing.unit, "import targets");

  // Without published import_targets, empty projected edges never claim measured 0 outgoing imports for a module.
  const unpublished = makeItem("unpub");
  const unpubComplete = extractItemMetrics([unpublished], {
    edges: [],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: importsOnly,
  });
  assert.equal(unpubComplete.get("unpub")?.outgoing.value, null);
  assert.equal(unpubComplete.get("unpub")?.outgoing.availability, "unavailable");

  // Mixed non-call (`imports + declared`) selection keeps one consistent `out` unit across rows:
  // never mixes `import target` on an external-only row with `out` sites on a declared-requires row,
  // and never misreports the external-only module as measured 0 out.
  const declarer = makeItem("declarer", {
    import_targets: { count: 2, level: "normal", lower_bound: false },
  });
  const mixedNonCall = extractItemMetrics([extComplete, declarer], {
    edges: [makeEdge("req-1", { source: "declarer", target: "ext", kind: "requires", resolution: "declared", origin: "declared_contract", count: 1 })],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site", "requires"]),
  });
  assert.equal(mixedNonCall.get("ext")?.outgoing.value, null);
  assert.equal(mixedNonCall.get("ext")?.outgoing.availability, "unavailable");
  assert.match(mixedNonCall.get("ext")?.outgoing.note ?? "", /external\/builtin imports omitted/i);
  assert.equal(mixedNonCall.get("declarer")?.outgoing.value, 1);
  assert.equal(mixedNonCall.get("declarer")?.outgoing.unit, "out");
  assert.equal(mixedNonCall.get("declarer")?.outgoing.availability, "lower_bound");

  // Mixed `imports + calls` or omitted `activeKinds` in a scan-backed view stays unavailable (AD-4027).
  const mixedWithCalls = extractItemMetrics([extComplete, declarer], {
    edges: [makeEdge("call-1", { source: "declarer", target: "ext", kind: "call", count: 1 })],
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site", "call", "source_call"]),
  });
  assert.equal(mixedWithCalls.get("ext")?.outgoing.value, null);
  assert.equal(mixedWithCalls.get("ext")?.outgoing.availability, "unavailable");
  assert.equal(mixedWithCalls.get("ext")?.outgoing.note, "Call counts not published");
  assert.equal(mixedWithCalls.get("declarer")?.outgoing.value, null);
  assert.equal(mixedWithCalls.get("declarer")?.outgoing.availability, "unavailable");
  assert.equal(mixedWithCalls.get("declarer")?.outgoing.note, "Call counts not published");
});

test("outgoing counting unit and hotspot ranking stay invariant when adding an unrelated call edge", () => {
  // Module A: 3 import sites -> 1 distinct target; Module B: 2 import sites -> 2 distinct targets;
  // Module E: external-only import (1 distinct target, 0 projected local edges).
  const modA = makeItem("a", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
  });
  const modB = makeItem("b", {
    import_targets: { count: 2, level: "normal", lower_bound: false },
  });
  const modE = makeItem("e", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
  });
  const modX = makeItem("x", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const modY = makeItem("y", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const modC = makeItem("c", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const modD = makeItem("d", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const items = [modA, modB, modE, modX, modY, modC, modD];

  const importEdges: MapEdge[] = [
    makeEdge("a-to-x", { source: "a", target: "x", kind: "import_site", count: 3 }),
    makeEdge("b-to-x", { source: "b", target: "x", kind: "import_site", count: 1 }),
    makeEdge("b-to-y", { source: "b", target: "y", kind: "import_site", count: 1 }),
  ];
  const unrelatedCall = makeEdge("c-calls-d", {
    source: "c",
    target: "d",
    kind: "call",
    resolution: "resolved",
    count: 1,
  });
  const withUnrelatedCall = [...importEdges, unrelatedCall];

  // 1. Imports-only: distinct `import_targets` consistently across all modules; B (2) > A (1).
  // Adding unrelated C -> D call changes neither A/B/E metrics nor relative ranking.
  const importsOnlyKinds = new Set(["import", "import_site"] as const);
  const impBefore = extractItemMetrics(items, {
    edges: importEdges,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: importsOnlyKinds,
  });
  const impAfter = extractItemMetrics(items, {
    edges: withUnrelatedCall,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: importsOnlyKinds,
  });
  assert.deepEqual(impAfter.get("a")?.outgoing, impBefore.get("a")?.outgoing);
  assert.deepEqual(impAfter.get("b")?.outgoing, impBefore.get("b")?.outgoing);
  assert.deepEqual(impAfter.get("e")?.outgoing, impBefore.get("e")?.outgoing);
  assert.equal(impBefore.get("a")?.outgoing.value, 1);
  assert.equal(impBefore.get("a")?.outgoing.unit, "import target");
  assert.equal(impBefore.get("b")?.outgoing.value, 2);
  assert.equal(impBefore.get("b")?.outgoing.unit, "import targets");
  assert.equal(impBefore.get("e")?.outgoing.value, 1);
  assert.equal(impBefore.get("e")?.outgoing.unit, "import target");
  const impRankBefore = sortInventoryItems([modA, modB], "outgoing", "desc", impBefore).map(item => item.id);
  const impRankAfter = sortInventoryItems([modA, modB], "outgoing", "desc", impAfter).map(item => item.id);
  assert.deepEqual(impRankBefore, ["b", "a"]);
  assert.deepEqual(impRankAfter, impRankBefore);

  // 2. Mixed non-call kinds (`imports + declared`):
  // relationship-site counts (`out`) consistently across all rows; A (3 out) > B (2 out), E unavailable.
  // Adding unrelated C -> D call changes neither A/B/E metrics nor relative ranking,
  // and never mixes `import target(s)` with `out` in the same sort.
  const mixedNonCallKinds = new Set(["import", "import_site", "requires"] as const);
  const nonCallBefore = extractItemMetrics(items, {
    edges: importEdges,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: mixedNonCallKinds,
  });
  const nonCallAfter = extractItemMetrics(items, {
    edges: withUnrelatedCall,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: mixedNonCallKinds,
  });
  assert.deepEqual(nonCallAfter.get("a")?.outgoing, nonCallBefore.get("a")?.outgoing);
  assert.deepEqual(nonCallAfter.get("b")?.outgoing, nonCallBefore.get("b")?.outgoing);
  assert.deepEqual(nonCallAfter.get("e")?.outgoing, nonCallBefore.get("e")?.outgoing);
  assert.equal(nonCallBefore.get("a")?.outgoing.value, 3);
  assert.equal(nonCallBefore.get("a")?.outgoing.unit, "out");
  assert.equal(nonCallBefore.get("a")?.outgoing.availability, "measured");
  assert.equal(nonCallBefore.get("b")?.outgoing.value, 2);
  assert.equal(nonCallBefore.get("b")?.outgoing.unit, "out");
  assert.equal(nonCallBefore.get("b")?.outgoing.availability, "measured");
  assert.equal(nonCallBefore.get("e")?.outgoing.value, null);
  assert.equal(nonCallBefore.get("e")?.outgoing.availability, "unavailable");

  for (const map of [nonCallBefore, nonCallAfter]) {
    for (const entry of map.values()) {
      if (entry.outgoing.value !== null) {
        assert.equal(entry.outgoing.unit, "out");
      }
    }
  }

  const rankBefore = sortInventoryItems([modA, modB, modE], "outgoing", "desc", nonCallBefore).map(item => item.id);
  const rankAfter = sortInventoryItems([modA, modB, modE], "outgoing", "desc", nonCallAfter).map(item => item.id);
  assert.deepEqual(rankBefore, ["a", "b", "e"]);
  assert.deepEqual(rankAfter, rankBefore);

  // 3. Call-participating selections (`imports + calls` and omitted `activeKinds` in scan-backed views):
  // per AD-4027, incoming and outgoing stay honestly unavailable ("Call counts not published").
  const callParticipatingSelections: ReadonlyArray<ReadonlySet<"import" | "import_site" | "call" | "source_call"> | undefined> = [
    new Set(["import", "import_site", "call", "source_call"]),
    undefined,
  ];
  for (const activeKinds of callParticipatingSelections) {
    for (const edges of [importEdges, withUnrelatedCall]) {
      const callMetrics = extractItemMetrics(items, {
        edges,
        artifact: "verification",
        scopeComplete: true,
        coverageComplete: true,
        activeKinds,
      });
      for (const entry of callMetrics.values()) {
        assert.equal(entry.incoming.value, null);
        assert.equal(entry.incoming.availability, "unavailable");
        assert.equal(entry.incoming.note, "Call counts not published");
        assert.equal(entry.outgoing.value, null);
        assert.equal(entry.outgoing.availability, "unavailable");
        assert.equal(entry.outgoing.note, "Call counts not published");
      }
    }
  }
});

test("AD-4027: Studio never sums call or source_call edges into incoming/outgoing counts", () => {
  // Even when a single call produces multiple map edges (e.g. candidate targets + source_call)
  // AND item.recorded_calls is published, incoming/outgoing stay unavailable ("Call counts not published").
  const modA = makeItem("a", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
    recorded_calls: 5,
    physical_lines: { count: 120, level: "normal", lower_bound: false },
  });
  const modB = makeItem("b", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
    recorded_calls: 0,
    physical_lines: { count: 30, level: "normal", lower_bound: false },
  });
  const modC = makeItem("c", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });

  // One call site represented by multiple map edges (`call` to two targets + `source_call`).
  const multiEdgeOneCall: MapEdge[] = [
    makeEdge("call-cand-1", { source: "a", target: "b", kind: "call", resolution: "candidate", count: 2 }),
    makeEdge("call-cand-2", { source: "a", target: "c", kind: "call", resolution: "candidate", count: 2 }),
    makeEdge("source-call-1", { source: "a", target: "b", kind: "source_call", resolution: "source_candidate", count: 1 }),
  ];

  const callSelections: ReadonlyArray<ReadonlySet<"call" | "source_call" | "import" | "import_site" | "requires"> | undefined> = [
    new Set(["call", "source_call"]),
    new Set(["call"]),
    new Set(["source_call"]),
    new Set(["import", "import_site", "call", "source_call"]),
    new Set(["requires", "call"]),
    undefined,
  ];

  for (const artifact of ["discovery", "verification"] as const) {
    for (const activeKinds of callSelections) {
      for (const edges of [[], multiEdgeOneCall]) {
        const metrics = extractItemMetrics([modA, modB, modC], {
          edges,
          artifact,
          observedOnly: artifact === "discovery",
          scopeComplete: true,
          coverageComplete: true,
          activeKinds,
        });
        for (const id of ["a", "b", "c"]) {
          const entry = metrics.get(id)!;
          assert.equal(entry.incoming.value, null);
          assert.equal(entry.incoming.availability, "unavailable");
          assert.equal(entry.incoming.note, "Call counts not published");
          assert.equal(formatMetricBadge(entry.incoming).text, "Unknown");
          assert.match(formatMetricBadge(entry.incoming).title, /Call counts not published/);
          assert.equal(entry.outgoing.value, null);
          assert.equal(entry.outgoing.availability, "unavailable");
          assert.equal(entry.outgoing.note, "Call counts not published");
          assert.equal(formatMetricBadge(entry.outgoing).text, "Unknown");
          assert.match(formatMetricBadge(entry.outgoing).title, /Call counts not published/);
        }
        // Size (physical_lines) remains unaffected and sortable.
        assert.equal(metrics.get("a")?.lines.value, 120);
        assert.equal(metrics.get("b")?.lines.value, 30);
      }
    }
  }

  // Non-call facets continue working with one consistent unit even when call edges are in `edges`.
  const importsOnly = extractItemMetrics([modA, modB], {
    edges: multiEdgeOneCall,
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
  });
  assert.equal(importsOnly.get("a")?.outgoing.value, 1);
  assert.equal(importsOnly.get("a")?.outgoing.unit, "import target");
  assert.equal(importsOnly.get("a")?.outgoing.availability, "measured");
  assert.equal(importsOnly.get("a")?.incoming.value, 0);
  assert.equal(importsOnly.get("a")?.incoming.availability, "measured");

  const declaredEdges: MapEdge[] = [
    ...multiEdgeOneCall,
    makeEdge("req-ab", { source: "a", target: "b", kind: "requires", resolution: "declared", origin: "declared_contract", count: 1 }),
  ];
  const declaredOnly = extractItemMetrics([modA, modB], {
    edges: declaredEdges,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["requires"]),
  });
  assert.equal(declaredOnly.get("a")?.outgoing.value, 1);
  assert.equal(declaredOnly.get("a")?.outgoing.unit, "out");
  assert.equal(declaredOnly.get("a")?.outgoing.availability, "measured");
  assert.equal(declaredOnly.get("b")?.incoming.value, 1);
  assert.equal(declaredOnly.get("b")?.incoming.unit, "in");
  assert.equal(declaredOnly.get("b")?.incoming.availability, "measured");

  const ifaceEdges: MapEdge[] = [
    ...multiEdgeOneCall,
    makeEdge("iface-ab", { source: "a", target: "b", kind: "interface", resolution: "declared", origin: "declared_contract", count: 2 }),
  ];
  const interfacesOnly = extractItemMetrics([modA, modB], {
    edges: ifaceEdges,
    artifact: "verification",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["interface"]),
  });
  assert.equal(interfacesOnly.get("a")?.outgoing.value, 2);
  assert.equal(interfacesOnly.get("b")?.incoming.value, 2);
});

test("explicit empty activeKinds never collapses to all kinds or falls back to import_targets", () => {
  const mod = makeItem("a", {
    import_targets: { count: 3, level: "normal", lower_bound: false },
  });
  const helper = makeItem("b");
  const edge = makeEdge("imp-1", { source: "a", target: "b", kind: "import_site", count: 1 });

  const importsEnabled = extractItemMetrics([mod, helper], {
    edges: [edge],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
  });
  assert.equal(importsEnabled.get("a")?.outgoing.value, 3);
  assert.equal(importsEnabled.get("a")?.outgoing.unit, "import targets");

  const allDisabled = extractItemMetrics([mod, helper], {
    edges: [edge],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(),
  });
  assert.equal(allDisabled.get("a")?.outgoing.value, 0);
  assert.equal(allDisabled.get("a")?.outgoing.unit, "out");
  assert.equal(allDisabled.get("a")?.outgoing.availability, "measured");
  assert.equal(allDisabled.get("b")?.incoming.value, 0);
  assert.equal(allDisabled.get("b")?.incoming.availability, "measured");

  // Target artifact with empty activeKinds must not trigger vacuous observedKindsOnly ("No source scan").
  const targetEmptyKinds = extractItemMetrics([mod], {
    edges: [],
    artifact: "target",
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(),
  });
  assert.equal(targetEmptyKinds.get("a")?.outgoing.value, 0);
  assert.equal(targetEmptyKinds.get("a")?.outgoing.availability, "measured");
});

test("boundary and direction filters prevent unfiltered import_targets aggregate from leaking into outgoing", () => {
  const modA = makeItem("a", {
    import_targets: { count: 2, level: "normal", lower_bound: false },
  });
  const modB = makeItem("b");
  const modC = makeItem("c");
  const incomingEdge = makeEdge("c-to-a", {
    source: "c",
    target: "a",
    kind: "import_site",
    scope_class: "internal",
    count: 1,
  });
  const outgoingEdge = makeEdge("a-to-b", {
    source: "a",
    target: "b",
    kind: "import_site",
    scope_class: "internal",
    count: 1,
  });

  // Unfiltered: uses published import_targets aggregate (2 import targets).
  const unfiltered = extractItemMetrics([modA, modB, modC], {
    edges: [incomingEdge, outgoingEdge],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "all",
    directionFilter: "all",
  });
  assert.equal(unfiltered.get("a")?.outgoing.value, 2);
  assert.equal(unfiltered.get("a")?.outgoing.unit, "import targets");

  // Direction = Incoming (edges filtered to c -> a): modA has 0 outgoing in the filtered view,
  // NEVER the unfiltered 2 import targets!
  const incomingOnly = extractItemMetrics([modA, modB, modC], {
    edges: [incomingEdge],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "all",
    directionFilter: "in",
  });
  assert.equal(incomingOnly.get("a")?.incoming.value, 1);
  assert.equal(incomingOnly.get("a")?.outgoing.value, 0);
  assert.equal(incomingOnly.get("a")?.outgoing.unit, "out");
  assert.equal(incomingOnly.get("a")?.outgoing.availability, "measured");

  // Boundary = Crossing (all internal edges filtered out -> empty edges):
  // must NEVER leak unfiltered 2 import targets AND must NEVER falsely claim measured 0 out
  // because external/builtin import_site records are omitted from map edges.
  const crossingEmpty = extractItemMetrics([modA, modB, modC], {
    edges: [],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "crossing",
    directionFilter: "all",
  });
  assert.equal(crossingEmpty.get("a")?.outgoing.value, null);
  assert.equal(crossingEmpty.get("a")?.outgoing.availability, "unavailable");

  // Boundary = Internal (internal local edges are projected): uses filtered count (1 out), not 2 import targets.
  const internalOnly = extractItemMetrics([modA, modB, modC], {
    edges: [incomingEdge, outgoingEdge],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "internal",
    directionFilter: "all",
  });
  assert.equal(internalOnly.get("a")?.outgoing.value, 1);
  assert.equal(internalOnly.get("a")?.outgoing.unit, "out");
  assert.equal(internalOnly.get("a")?.outgoing.availability, "measured");
});

test("applyRelationshipFilters handles group-aware direction filtering matching layout isWithin", () => {
  const layerDelivery: StudioItem = { id: "layer:delivery", name: "delivery", kind: "layer", parent: "system" };
  const dirApi: StudioItem = { id: "dir:api", name: "api", kind: "directory", parent: "system", layer_group: "layer:delivery" };
  const dirCore: StudioItem = { id: "dir:core", name: "core", kind: "directory", parent: "system" };
  const modA = makeItem("a", { parent: "dir:api" });
  const modB = makeItem("b", { parent: "dir:core" });
  const modC = makeItem("c", { parent: "dir:core" });
  const edgeAB = makeEdge("a-to-b", { source: "a", target: "b", kind: "import_site" });
  const edgeCA = makeEdge("c-to-a", { source: "c", target: "a", kind: "import_site" });
  const page = makePage({
    parent: "system",
    groups: [layerDelivery, dirApi, dirCore],
    items: [modA, modB, modC],
    edges: [edgeAB, edgeCA],
  });

  // Selecting directory group dir:api with Outgoing retains descendant edge a -> b and hides c -> a.
  const dirOut = applyRelationshipFilters(
    page.edges,
    { direction: "out", kinds: new Set(["imports"]), baselineKinds: new Set(["imports"]), distance: "direct", boundary: "all" },
    "dir:api",
    page,
  );
  assert.deepEqual(dirOut.visible.map(edge => edge.id), ["a-to-b"]);
  assert.equal(dirOut.hiddenByDirection, 1);
  assert.equal(dirOut.hiddenTotal, 1);

  // Selecting directory group dir:api with Incoming retains c -> a and hides a -> b.
  const dirIn = applyRelationshipFilters(
    page.edges,
    { direction: "in", kinds: new Set(["imports"]), baselineKinds: new Set(["imports"]), distance: "direct", boundary: "all" },
    "dir:api",
    page,
  );
  assert.deepEqual(dirIn.visible.map(edge => edge.id), ["c-to-a"]);
  assert.equal(dirIn.hiddenByDirection, 1);

  // Nested group containment: selecting outer layer:delivery retains a -> b under Outgoing.
  const layerOut = applyRelationshipFilters(
    page.edges,
    { direction: "out", kinds: new Set(["imports"]), baselineKinds: new Set(["imports"]), distance: "direct", boundary: "all" },
    "layer:delivery",
    page,
  );
  assert.deepEqual(layerOut.visible.map(edge => edge.id), ["a-to-b"]);
  assert.equal(layerOut.hiddenByDirection, 1);
});

test("drawableEndpointIds matches MapDiagram owner-inclusive rule for declared requires edges", () => {
  const childA = makeItem("component:child_a", { kind: "component", path: null });
  const childB = makeItem("component:child_b", { kind: "component", path: null });
  const page = makePage({
    parent: "component:parent",
    items: [childA, childB],
    scope_chain: [
      { id: "system", name: "System", kind: "system" },
      { id: "component:parent", name: "parent", kind: "component" },
    ],
  });

  // 1. Owner-to-child declared requires edge: owner is in scope_chain only -> drawn, NOT missingEndpoint.
  const ownerEdge = makeEdge("req-owner", {
    source: "component:parent",
    target: "component:child_a",
    kind: "requires",
    resolution: "declared",
    origin: "declared_contract",
    drawn: true,
  });
  const ownerIds = drawableEndpointIds(page, [ownerEdge], "declared");
  assert.equal(ownerIds.has("component:parent"), true);
  const ownerSel = selectRelations([ownerEdge], "declared", ownerIds);
  assert.equal(ownerSel.drawn.length, 1);
  assert.equal(ownerSel.notDrawn.missingEndpoint, 0);

  // 2. Child-to-child declared requires edge: drawn without adding owner.
  const childEdge = makeEdge("req-child", {
    source: "component:child_a",
    target: "component:child_b",
    kind: "requires",
    resolution: "declared",
    origin: "declared_contract",
    drawn: true,
  });
  const childIds = drawableEndpointIds(page, [childEdge], "declared");
  assert.equal(childIds.has("component:parent"), false);
  const childSel = selectRelations([childEdge], "declared", childIds);
  assert.equal(childSel.drawn.length, 1);
  assert.equal(childSel.notDrawn.missingEndpoint, 0);

  // 3. Genuinely missing endpoint on declared facet still reports missingEndpoint and diagnosis.
  const missingTargetEdge = makeEdge("req-missing", {
    source: "component:parent",
    target: "component:offpage",
    kind: "requires",
    resolution: "declared",
    origin: "declared_contract",
    drawn: true,
  });
  const missingIds = drawableEndpointIds(page, [missingTargetEdge], "declared");
  const missingSel = selectRelations([missingTargetEdge], "declared", missingIds);
  assert.equal(missingSel.drawn.length, 0);
  assert.equal(missingSel.notDrawn.missingEndpoint, 1);
  const missingDiag = diagnoseEmptyState({
    facet: "declared",
    response: { ...page, edges: [missingTargetEdge] },
    hasScan: true,
    missingEndpointCount: missingSel.notDrawn.missingEndpoint,
  });
  assert.equal(missingDiag.reason, "missing_endpoint");

  // 4. Non-declared facet does NOT add owner from scope_chain.
  const importFromOwner = makeEdge("imp-owner", {
    source: "component:parent",
    target: "component:child_a",
    kind: "import_site",
    drawn: true,
  });
  const importIds = drawableEndpointIds(page, [importFromOwner], "imports");
  assert.equal(importIds.has("component:parent"), false);
  const importSel = selectRelations([importFromOwner], "imports", importIds);
  assert.equal(importSel.notDrawn.missingEndpoint, 1);
});

test("diagnoseEmptyState preserves within-card calls before declaring zero observed and agrees with emptyFacetInfo", () => {
  const completeCalls = { complete: true, truncated: false, observed_only: false, call_coverage_partial: false } as const;
  const withinCardCall = makeEdge("call-within", {
    source: "component:a",
    target: "component:a",
    kind: "call",
    resolution: "resolved",
    scope_class: "internal",
    drawn: false,
    count: 6,
  });

  // 1. Complete, tests-included response with 6 resolved within-card calls must NOT claim zero_observed.
  const withCallsPage = makePage({
    edges: [withinCardCall],
    scope_complete: true,
    coverage: completeCalls,
  });
  const withCallsDiag = diagnoseEmptyState({
    facet: "calls",
    response: withCallsPage,
    hasScan: true,
    hideTests: false,
  });
  const withCallsInfo = emptyFacetInfo("calls", withCallsPage, true, 0, 1);
  assert.equal(withCallsDiag.reason, "within_card_only");
  assert.notEqual(withCallsDiag.title, "Zero observed relationships");
  assert.match(withCallsDiag.detail, /6 sites within one card/);
  assert.match(withCallsInfo?.detail ?? "", /6 sites within one card/);
  const inspect = withCallsDiag.actions.find(action => action.kind === "inspect_evidence");
  assert.equal(inspect?.edge?.id, "call-within");

  // 2. Zero-calls control (same complete, tests-included response with 0 calls) reports Zero observed relationships.
  const zeroCallsPage = makePage({
    edges: [],
    scope_complete: true,
    coverage: completeCalls,
  });
  const zeroCallsDiag = diagnoseEmptyState({
    facet: "calls",
    response: zeroCallsPage,
    hasScan: true,
    hideTests: false,
  });
  assert.equal(zeroCallsDiag.reason, "zero_observed");
  assert.equal(zeroCallsDiag.title, "Zero observed relationships");

  // 3. Production-only (hideTests: true) still surfaces observed within-card calls and offers both actions.
  const prodWithinDiag = diagnoseEmptyState({
    facet: "calls",
    response: withCallsPage,
    hasScan: true,
    hideTests: true,
  });
  assert.equal(prodWithinDiag.reason, "within_card_only");
  assert.ok(prodWithinDiag.actions.some(action => action.kind === "inspect_evidence"));
  assert.ok(prodWithinDiag.actions.some(action => action.kind === "include_tests"));

  // 4. Incomplete coverage keeps reason unloaded_results while still preserving the 6 within-card sites.
  const incompletePage = makePage({
    edges: [withinCardCall],
    scope_complete: false,
    coverage: completeCalls,
  });
  const incompleteDiag = diagnoseEmptyState({
    facet: "calls",
    response: incompletePage,
    hasScan: true,
    hideTests: false,
  });
  assert.equal(incompleteDiag.reason, "unloaded_results");
  assert.match(incompleteDiag.detail, /6 sites recorded within one card/);
  assert.equal(incompleteDiag.actions.find(action => action.kind === "inspect_evidence")?.edge?.id, "call-within");
});

test("extractItemMetrics reconciles overlapping import and import_site records for both internal and boundary edges", () => {
  const modA = makeItem("a", {
    import_targets: { count: 1, level: "normal", lower_bound: false },
  });
  const modB = makeItem("b", {
    import_targets: { count: 0, level: "normal", lower_bound: false },
  });
  const items = [modA, modB];

  // Internal A -> B (`import` + `import_site`, weight 1 each) counts as 1.
  const internalOverlap = extractItemMetrics(items, {
    edges: [
      makeEdge("int-import", { source: "a", target: "b", kind: "import", scope_class: "internal", count: 1 }),
      makeEdge("int-site", { source: "a", target: "b", kind: "import_site", scope_class: "internal", count: 1 }),
    ],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "internal",
  });
  assert.equal(internalOverlap.get("a")?.outgoing.value, 1);
  assert.equal(internalOverlap.get("b")?.incoming.value, 1);
  assert.equal(internalOverlap.get("a")?.outgoing.availability, "measured");
  assert.equal(internalOverlap.get("b")?.incoming.availability, "measured");

  // Boundary A -> B (`import` + `import_site`, weight 1 each) counts as 1 (NOT 2).
  const boundaryOverlap = extractItemMetrics(items, {
    edges: [
      makeEdge("bnd-import", { source: "a", target: "b", kind: "import", scope_class: "boundary", count: 1 }),
      makeEdge("bnd-site", { source: "a", target: "b", kind: "import_site", scope_class: "boundary", count: 1 }),
    ],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "crossing",
  });
  assert.equal(boundaryOverlap.get("a")?.outgoing.value, 1);
  assert.equal(boundaryOverlap.get("b")?.incoming.value, 1);
  assert.equal(boundaryOverlap.get("a")?.outgoing.availability, "measured");
  assert.equal(boundaryOverlap.get("b")?.incoming.availability, "measured");

  // Two genuinely distinct boundary import sites (weight 2) alongside aggregate (weight 1) count as 2.
  const boundaryDistinctSites = extractItemMetrics(items, {
    edges: [
      makeEdge("bnd-import", { source: "a", target: "b", kind: "import", scope_class: "boundary", count: 1 }),
      makeEdge("bnd-sites", { source: "a", target: "b", kind: "import_site", scope_class: "boundary", count: 2 }),
    ],
    artifact: "discovery",
    observedOnly: true,
    scopeComplete: true,
    coverageComplete: true,
    activeKinds: new Set(["import", "import_site"]),
    boundaryFilter: "crossing",
  });
  assert.equal(boundaryDistinctSites.get("a")?.outgoing.value, 2);
  assert.equal(boundaryDistinctSites.get("b")?.incoming.value, 2);
});

test("canLoadMoreDiscovery only advertises load_remaining when discovery inventory is unloaded and idle", () => {
  const loadedPage = makePage({ scope_complete: false, scope_truncated: true });
  assert.equal(canLoadMoreDiscovery(null), false);
  assert.equal(canLoadMoreDiscovery(undefined), false);
  assert.equal(canLoadMoreDiscovery({ inventory: null, loading: false }), true);
  assert.equal(canLoadMoreDiscovery({ inventory: null, loading: true }), false);
  assert.equal(canLoadMoreDiscovery({ inventory: loadedPage, loading: false }), false);

  const alreadyLoadedDiag = diagnoseEmptyState({
    facet: "imports",
    response: loadedPage,
    hasScan: true,
    canLoadMore: canLoadMoreDiscovery({ inventory: loadedPage, loading: false }),
  });
  assert.equal(alreadyLoadedDiag.reason, "unloaded_results");
  assert.equal(alreadyLoadedDiag.actions.some(action => action.kind === "load_remaining"), false);

  const unloadedDiag = diagnoseEmptyState({
    facet: "imports",
    response: loadedPage,
    hasScan: true,
    canLoadMore: canLoadMoreDiscovery({ inventory: null, loading: false }),
  });
  assert.equal(unloadedDiag.reason, "unloaded_results");
  assert.equal(unloadedDiag.actions.some(action => action.kind === "load_remaining"), true);
});
