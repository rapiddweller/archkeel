import assert from "node:assert/strict";
import { test } from "node:test";
import {
  decodeCanonicalFindingsPage, decodeGroupedFindingsPage, decodeReviewResponse,
} from "../../src/studio/src/api/studio-api-review.js";
import type { DesignScope } from "../../src/studio/src/design-model/contracts.js";
import { componentModel } from "../../src/studio/src/inspector/design/view-model.js";
import type { MapEdge, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  findMatchingMapEdge, matchesRelationship, reconcileFacetSelection, reconcileWorkspaceRelationship,
  relationshipContextFromBundle, relationshipContextFromEdge, relationshipContextFromPair,
} from "../../src/studio/src/workspace/relationship-context.js";
import { facets } from "../../src/studio/src/workspace/workspace-state.js";
import { aggregateSummary } from "../../src/studio/src/inspector/Relations.js";
import {
  bundleCountSummary, endpointLabel, scopeCoverageNotice, selectedUnitCount,
} from "../../src/studio/src/inspector/SelectedRelation.js";

test("relationship context preserves direction and ignores display_name-only collisions", () => {
  const runtime: StudioItem = {
    id: "component:runtime", name: "runtime", display_name: "Shared Label", kind: "component", parent: "system",
  };
  const io: StudioItem = {
    id: "component:io", name: "io", display_name: "Shared Label", kind: "component", parent: "system",
  };
  const runtimeMod: StudioItem = {
    id: "module:app.runtime.run", name: "app.runtime.run", kind: "module", parent: "component:runtime",
  };
  const ioMod: StudioItem = {
    id: "module:app.io.store", name: "app.io.store", kind: "module", parent: "component:io",
  };
  const items = new Map([runtime, io, runtimeMod, ioMod].map(item => [item.id, item]));

  const reqEdge: MapEdge = {
    id: "req:runtime->io", source: "component:runtime", target: "component:io",
    kind: "requires", resolution: "declared", scope_class: "internal", origin: "declared", drawn: true,
  };
  const modCall: MapEdge = {
    id: "call:run->store", source: "module:app.runtime.run", target: "module:app.io.store",
    kind: "call", resolution: "resolved", scope_class: "internal", origin: "observed_static", drawn: true,
  };
  const reversedEdge: MapEdge = {
    id: "imp:io->runtime", source: "component:io", target: "component:runtime",
    kind: "import", resolution: "local", scope_class: "internal", origin: "observed_static", drawn: true,
  };

  const ctx = relationshipContextFromEdge(reqEdge, items);
  assert.equal(ctx.consumer, "runtime");
  assert.equal(ctx.provider, "io");
  assert.equal(matchesRelationship(modCall, ctx, items), true);
  assert.equal(matchesRelationship(reversedEdge, ctx, items), false);
  const otherSource = { ...ioMod, id: "module:app.io.runtime", name: "runtime" };
  const otherTarget = { ...runtimeMod, id: "module:app.runtime.io", name: "io" };
  items.set(otherSource.id, otherSource);
  items.set(otherTarget.id, otherTarget);
  const collision = { ...modCall, id: "call:other", source: otherSource.id, target: otherTarget.id };
  assert.equal(matchesRelationship(collision, ctx, items), false);

  const pairCtx = relationshipContextFromPair({ consumer: "runtime", provider: "io" }, items);
  assert.equal(findMatchingMapEdge([reversedEdge, modCall], pairCtx, items)?.id, "call:run->store");
  assert.equal(findMatchingMapEdge([reversedEdge], pairCtx, items), null);

  // Unresolved target keeps provider empty so review queries never send an unowned target name.
  const unresolvedCall: MapEdge = {
    id: "call:unresolved", source: "module:app.runtime.run", target: null, target_name: "dynamic.fn",
    kind: "call", resolution: "unresolved", scope_class: "untargeted", origin: "observed_static", drawn: false,
  };
  const unresCtx = relationshipContextFromEdge(unresolvedCall, items);
  assert.equal(unresCtx.consumer, "runtime");
  assert.equal(unresCtx.provider, "");
  assert.equal(unresCtx.sourceComponentId, "component:runtime");
  assert.equal(unresCtx.targetComponentId, null);

  // Facet switching replaces a bundle from another facet and avoids binding a random edge on Structure.
  const impEdge: MapEdge = {
    id: "imp:run->store", source: "component:runtime", target: "component:io",
    kind: "import_site", resolution: "local", scope_class: "internal", origin: "observed_static", drawn: true,
  };
  const impBundle = { source: runtime, target: io, kind: "imports", origin: "observed_static" as const, relations: [impEdge] };
  const callBundle = { source: runtime, target: io, kind: "calls", origin: "observed_static" as const, relations: [modCall] };
  const callCtx = relationshipContextFromBundle(callBundle, items);
  const mapResponse = {
    snapshot: "s1", parent: "system", view: "components" as const, items: [runtime, io], groups: [], scope_chain: [],
    stubs: [], edges: [impEdge, modCall], next_cursor: null, total: 2, group_total: 0, stub_total: 0, edge_total: 2,
    scope_complete: true,
    scope_counts: {
      internal: { drawn: 2, underlying: 2, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
      external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
    },
  };

  // Keeping activeFacet === "imports" (no facet transition, e.g. Whiteboard local kind toggle)
  // preserves an explicitly selected call bundle or call edge instead of discarding it.
  const preservedBundle = reconcileFacetSelection(
    [impEdge, modCall], callCtx, null, callBundle, items, undefined, ["import", "import_site"], false,
  );
  assert.equal(preservedBundle.bundle, callBundle);
  assert.equal(preservedBundle.edge, null);
  assert.equal(preservedBundle.context, callCtx);
  assert.equal(reconcileWorkspaceRelationship({
    mode: "explore", activeFacet: "imports", facetChanged: false, facets, response: mapResponse,
    designScope: null, designLoading: false, relationshipContext: callCtx, edge: null, bundle: callBundle, items,
  }), null);
  assert.equal(reconcileWorkspaceRelationship({
    mode: "explore", activeFacet: "imports", facetChanged: false, facets, response: mapResponse,
    designScope: null, designLoading: false, relationshipContext: callCtx, edge: modCall, bundle: null, items,
  }), null);

  // Pair-only selection without an explicit edge/bundle still binds the active facet's matching edge.
  const boundFromPair = reconcileWorkspaceRelationship({
    mode: "explore", activeFacet: "imports", facetChanged: false, facets, response: mapResponse,
    designScope: null, designLoading: false, relationshipContext: pairCtx, edge: null, bundle: null, items,
  });
  assert.equal(boundFromPair?.edge?.id, "imp:run->store");
  assert.equal(boundFromPair?.bundle, null);

  // Real workspace facet transitions (imports -> calls -> structure) still reconcile selection.
  const toCalls = reconcileFacetSelection([impEdge, modCall], ctx, null, impBundle, items, undefined, ["call"], true);
  assert.equal(toCalls.bundle, null);
  assert.equal(toCalls.edge?.id, "call:run->store");
  assert.equal(toCalls.context.relationId, "call:run->store");
  assert.equal(toCalls.context.kind, "call");
  const workspaceToCalls = reconcileWorkspaceRelationship({
    mode: "explore", activeFacet: "calls", facetChanged: true, facets, response: mapResponse,
    designScope: null, designLoading: false, relationshipContext: ctx, edge: null, bundle: impBundle, items,
  });
  assert.equal(workspaceToCalls?.bundle, null);
  assert.equal(workspaceToCalls?.edge?.id, "call:run->store");
  const callsToStructure = reconcileFacetSelection(
    [impEdge, modCall], toCalls.context, toCalls.edge, toCalls.bundle, items, undefined, [], true,
  );
  assert.equal(callsToStructure.edge?.id, "call:run->store");
  assert.equal(callsToStructure.bundle, null);
  const bundleToStructure = reconcileWorkspaceRelationship({
    mode: "explore", activeFacet: "structure", facetChanged: true, facets, response: mapResponse,
    designScope: null, designLoading: false, relationshipContext: callCtx, edge: null, bundle: callBundle, items,
  });
  assert.equal(bundleToStructure?.bundle, null);
  assert.equal(bundleToStructure?.edge, null);
  const toStructure = reconcileFacetSelection([impEdge, modCall], pairCtx, null, null, items, undefined, [], true);
  assert.equal(toStructure.edge, null);
  assert.equal(toStructure.bundle, null);
});

test("selected relation helpers keep endpoints, unit labels and partial coverage explicit", () => {
  const consumer: StudioItem = { id: "component:consumer", name: "consumer", display_name: "Consumer", kind: "component" };
  assert.equal(endpointLabel("component:consumer", "raw", [consumer]), "Consumer");
  assert.equal(endpointLabel(null, "ignored", [consumer]), "Unresolved target");
  assert.equal(selectedUnitCount("call", 2, true), "2 call sites");
  assert.equal(selectedUnitCount("import_site", 3, true), "3 imported names");
  assert.equal(selectedUnitCount("inferred_receiver", 1, false), "1 inferred receiver use");
  assert.equal(selectedUnitCount("inferred_receiver", 2, true), "2 inferred receiver uses");
  assert.equal(selectedUnitCount("requires", 1, false), "1 declared grant");
  assert.equal(selectedUnitCount("call", null, true), "not measured");
  assert.equal(selectedUnitCount("call", undefined, true), "not established");

  // bundleCountSummary never fabricates 1 for unknown/null aggregate counts.
  const baseEdge: MapEdge = {
    id: "e1", source: "component:a", target: "component:b",
    kind: "call", resolution: "resolved", scope_class: "internal", origin: "observed_static", drawn: true,
  };
  assert.equal(bundleCountSummary({ relations: [{ ...baseEdge, aggregate: true, count: undefined }] }), "not established");
  assert.equal(
    bundleCountSummary({ relations: [{ ...baseEdge, aggregate: true, count: null as unknown as number }] }),
    "not measured",
  );
  assert.equal(
    bundleCountSummary({
      relations: [
        { ...baseEdge, id: "e1", count: 2 },
        { ...baseEdge, id: "e2", aggregate: true, count: undefined },
      ],
    }),
    "not established",
  );
  assert.equal(
    bundleCountSummary({
      relations: [
        { ...baseEdge, id: "e1", count: 2 },
        { ...baseEdge, id: "e2", count: null as unknown as number },
      ],
    }),
    "not measured",
  );
  assert.equal(
    bundleCountSummary({
      relations: [
        { ...baseEdge, id: "e1", count: 2 },
        { ...baseEdge, id: "e2", count: 3 },
      ],
    }),
    "5 call sites",
  );
  assert.equal(
    bundleCountSummary({
      relations: [
        { ...baseEdge, id: "e1", aggregate: true, count: undefined },
        { ...baseEdge, id: "e2", kind: "import_site", count: 3 },
      ],
    }),
    "Call: not established · 3 imported names",
  );

  // aggregateSummary separates inferred_receiver and omits client-side statement deduplication.
  const impEdges = Array.from({ length: 20 }, (_, i) => ({
    ...baseEdge, id: `imp:${i}`, kind: "import_site" as const, evidence_ids: [`EVD-${i}`],
  }));
  assert.equal(aggregateSummary(impEdges, 55, true), "20 imported names loaded (55 total) · partial page");
  assert.equal(
    aggregateSummary([{ ...baseEdge, id: "rx:1", kind: "inferred_receiver" }], 1, false),
    "1 inferred receiver use loaded (1 total)",
  );

  const baseResponse = {
    snapshot: "s1", parent: "system", view: "components" as const, items: [], groups: [], scope_chain: [], stubs: [], edges: [],
    scope_counts: {
      internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
      external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
    },
    next_cursor: null, total: 0, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
  };
  assert.match(
    scopeCoverageNotice({ ...baseResponse, coverage: { complete: true, truncated: false, call_coverage_partial: true } }, ["call"]) ?? "",
    /call coverage partial/,
  );
  assert.match(
    scopeCoverageNotice({ ...baseResponse, coverage: { complete: true, truncated: false } }, ["call"]) ?? "",
    /call coverage not confirmed/,
  );
  assert.equal(
    scopeCoverageNotice({ ...baseResponse, coverage: { complete: true, truncated: false } }, ["import_site"]),
    null,
  );
  assert.equal(
    scopeCoverageNotice({ ...baseResponse, coverage: { complete: true, truncated: false, call_coverage_partial: false } }, ["call"]),
    null,
  );
  assert.match(
    scopeCoverageNotice({ ...baseResponse, coverage: { complete: true, truncated: null, call_coverage_partial: false } }, ["import_site"]) ?? "",
    /snapshot truncation unknown/,
  );
  assert.match(
    scopeCoverageNotice({ ...baseResponse, coverage: undefined }, ["import_site"]) ?? "",
    /snapshot coverage not published/,
  );
});

test("review and grouped findings decoders validate contract shapes strictly", () => {
  const validReview = {
    snapshot: "snap-1",
    snapshot_id: "snap-1",
    verification_mode: "verification",
    verification_evidence_present: true,
    missing_verification_evidence: null,
    live_contract_revision: "a".repeat(64),
    evaluated_contract_revision: "a".repeat(64),
    source_commit: "b".repeat(40),
    source_digest: "c".repeat(64),
    input_freshness: "fresh",
    freshness: "fresh",
    stored_integrity: "not_verified",
    stored_integrity_reason: "Check completed.",
    consumer: "runtime",
    provider: "io",
    component: "",
    direction: "",
    scope_only: false,
    contract_grants: [],
    planned_declarations: [],
    migration_candidates: [],
    observed_accesses: [
      {
        relation_id: "rel-1",
        kind: "call",
        source_component: "runtime",
        target_component: "io",
        source_module: "app.runtime",
        target_module: "app.io",
        symbol: "open",
        binding: "app.io:open",
        origin: "observed",
        resolution: "resolved",
        evidence_id: "EVD-1",
        evidence_ids: ["EVD-1"],
        locations: [{ path: "src/runtime.py", line: 10 }],
        condition: "covered",
      },
    ],
    known_targets: ["app.io"],
    unresolved_sites: [],
    findings: [],
    coverage_gaps: [],
    condition_counts: { covered: 1, uncovered: 0, planned_unobserved: 0, undecided: 0 },
    component_boundary: null,
    counts: {
      drawn_relationships: 1,
      underlying_sites: 1,
      omitted_relationships: 0,
      unresolved_sites: 0,
      import_statements: 2,
      imported_names: 3,
      call_sites: 2,
      declared_grants: 1,
      unit: "relationships_and_sites",
      scope: "pair:runtime->io",
    },
    truncated: false,
    next_cursor: null,
  };
  assert.equal(decodeReviewResponse(validReview).observed_accesses[0].condition, "covered");
  assert.equal(decodeReviewResponse(validReview).counts.import_statements, 2);
  assert.equal(decodeReviewResponse({
    ...validReview,
    counts: { ...validReview.counts, import_statements: null, imported_names: null, call_sites: null },
  }).counts.call_sites, null);
  assert.throws(() => decodeReviewResponse({
    ...validReview,
    counts: { ...validReview.counts, call_sites: -1 },
  }));
  const evidence = { covered_sites: 1, violation_sites: 0, provider: "io", interface: "api", operation: "run", binding: "app.io:run",
    definition_id: "definition:1", definition_evidence: "observed", source_reference: "source:1",
    source_evidence: "reference_published" };
  assert.equal(decodeReviewResponse({ ...validReview, interface_operation_status: "matched",
    interface_implementations: [evidence] }).interface_implementations?.[0].definition_id, "definition:1");
  assert.throws(() => decodeReviewResponse({ ...validReview, interface_implementations: [{ ...evidence, source_evidence: "proven" }] }));
  assert.throws(() => decodeReviewResponse({ ...validReview, interface_implementations: [{ ...evidence, violation_sites: -1 }] }));
  assert.throws(() => decodeReviewResponse({ ...validReview, interface_operation_status: "pass" }));
  assert.equal(decodeReviewResponse({ ...validReview, interface_implementations_total: 3 }).interface_implementations_total, 3);
  assert.throws(() => decodeReviewResponse({ ...validReview, interface_implementations_total: -1 }));

  assert.throws(() => decodeReviewResponse({
    ...validReview,
    freshness: "bogus",
  }));
  assert.throws(() => decodeReviewResponse({
    ...validReview,
    migration_candidates: [{
      kind: "indirect_migration_candidate",
      equivalence_inferred: true,
      planned_declarations: [],
      observed_sites: [],
      note: "bad",
    }],
  }));
  assert.throws(() => decodeReviewResponse({
    ...validReview,
    observed_accesses: [{ ...validReview.observed_accesses[0], condition: "invented" }],
  }));

  const grouped = {
    snapshot: "snap-1",
    freshness: "fresh",
    group_by: "pair_cause",
    items: [{
      consumer: "runtime",
      provider: "io",
      cause: "missing grant",
      count: 2,
      sample_finding_ids: ["VIO-1", "VIO-2"],
      rule_ids: ["REQUIRES"],
    }],
    rationales: { REQUIRES: "Only granted ops." },
    total: 1,
    total_findings: 2,
    truncated: false,
    next_cursor: null,
  };
  assert.equal(decodeGroupedFindingsPage(grouped).total_findings, 2);
  assert.throws(() => decodeGroupedFindingsPage({ ...grouped, group_by: "other" }));

  const canonical = {
    snapshot: "snap-1",
    freshness: "fresh",
    items: [{
      id: "VIO-1",
      rule: "REQUIRES",
      source_component: "runtime",
      target_component: "io",
      source: "app.runtime",
      target: "app.io",
      cause: "missing grant",
      evidence: ["EVD-1"],
      locations: [{ path: "src/runtime.py", line: 12 }],
    }],
    rationales: { REQUIRES: "Only granted ops." },
    total: 1,
    truncated: false,
    next_cursor: null,
  };
  assert.equal(decodeCanonicalFindingsPage(canonical).items[0].id, "VIO-1");
});

test("componentModel flags published typed interfaces so raw bindings never contradict provides", () => {
  const ioItem: StudioItem = {
    id: "component:io",
    name: "io",
    display_name: "IO",
    kind: "component",
    parent: "system",
    public: ["storage.open"],
    responsibilities: ["Persist files."],
  };
  const scope: DesignScope = {
    view: "system",
    owner: { id: "system", name: "System", kind: "system" },
    members: [ioItem],
    context: [],
    dependencies: [],
    provider: null,
    contracts: new Map([["component:io", { path: "src/io/.archkeel.json", node: { id: "io" } }]]),
    interfaces: {
      state: "complete",
      items: [{
        id: "component:io:storage",
        name: "storage",
        providerId: "component:io",
        consumers: [],
        operations: [{
          id: "storage.open",
          name: "open",
          visibility: "public",
          parameters: [{ name: "path", type: "str" }],
          returns: "Handle",
          signatureStated: true,
        }],
        dataTypes: [{
          id: "type:Handle",
          name: "Handle",
          kind: "opaque",
          qualifiedName: "io.Handle",
          referencedBy: ["storage.open"],
        }],
        proposal: false,
      }],
    },
    holds: [],
  };
  const model = componentModel(scope, ioItem);
  assert.equal(model.hasTypedInterfaces, true);
  assert.equal(model.hasPublishedSignaturesOrTypes, true);
  assert.equal(model.providedInterfaceDetails.length, 1);

  const flatOnly = componentModel({ ...scope, interfaces: { state: "empty" } }, ioItem);
  assert.equal(flatOnly.hasTypedInterfaces, false);
  assert.equal(flatOnly.hasPublishedSignaturesOrTypes, false);
});
