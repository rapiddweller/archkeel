import assert from "node:assert/strict";
import { test } from "node:test";
import {
  decodeCanonicalFindingsPage, decodeGroupedFindingsPage, decodeReviewResponse,
} from "../../src/studio/src/api/studio-api-review.js";
import type { DesignScope } from "../../src/studio/src/design-model/contracts.js";
import { componentModel } from "../../src/studio/src/inspector/design/view-model.js";
import type { MapEdge, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  findMatchingMapEdge, matchesRelationship, relationshipContextFromEdge, relationshipContextFromPair,
} from "../../src/studio/src/workspace/relationship-context.js";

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
      unit: "relationships_and_sites",
      scope: "pair:runtime->io",
    },
    truncated: false,
    next_cursor: null,
  };
  assert.equal(decodeReviewResponse(validReview).observed_accesses[0].condition, "covered");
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
