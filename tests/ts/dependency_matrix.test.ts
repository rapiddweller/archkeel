import assert from "node:assert/strict";
import { test } from "node:test";
import { decodeAtlas } from "../../src/studio/src/api/studio-api-engineering.js";
import {
  canInspectComponentStep,
  describeMatrixCell,
  hasDirectedPathStep,
  importCount,
  pairKey,
  pathsForPair,
} from "../../src/studio/src/application/dependency-matrix-model.js";
import type { MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import type { VerificationFinding } from "../../src/studio/src/model/verification-model.js";
import { relationshipContextFromPair } from "../../src/studio/src/workspace/relationship-context.js";
import {
  beginScope, choose, finishScope, initialScope, system,
} from "../../src/studio/src/workspace/workspace-state.js";

const axis = (id: string, declared?: { count: number; lower_bound: boolean }) => ({
  id: `component:${id}`,
  label: id,
  part: "core",
  ...(declared ? { declared_interfaces: declared } : {}),
});

const cycleFinding: VerificationFinding = {
  id: "F-CYCLE-1",
  rule: "CYCLES",
  status: "FAIL",
  cause: "cycle between model and store",
  path: [
    { from: "model", to: "store", imports: 2, locations: [{ path: "src/model.rs", line: 10 }] },
    { from: "store", to: "model", possible: true, imports: 1 },
  ],
};

test("describeMatrixCell preserves direction, grant/violation/undecided flags, and missing counts", () => {
  const model = axis("model");
  const store = axis("store", { count: 2, lower_bound: true });

  // No route, grant, finding, or sites -> no cell rendered.
  assert.equal(
    describeMatrixCell({
      from: model, to: store, consumer: "model", provider: "store",
      route: undefined, grant: false, finding: false, sites: undefined,
      verified: true, peak: 5, inPublishedPath: false, formatCount: importCount,
    }),
    null,
  );

  // Grant-only cell reports unavailable import count (never 0 imports) and lower-bound interfaces.
  const grantOnly = describeMatrixCell({
    from: model, to: store, consumer: "model", provider: "store",
    route: undefined, grant: true, finding: false, sites: undefined,
    verified: true, peak: 5, inPublishedPath: false, formatCount: importCount,
  });
  assert.ok(grantOnly);
  assert.match(grantOnly.label, /model → store/);
  assert.match(grantOnly.label, /Import count unavailable/);
  assert.doesNotMatch(grantOnly.label, /0 imports/);
  assert.match(grantOnly.label, /declared grant/);
  assert.match(grantOnly.label, /Provider interfaces declared: ≥2/);
  assert.equal(grantOnly.uncertain, false);
  assert.equal(grantOnly.intensity, undefined);

  // Verified cell with undecided sites, violation, and directed published path step.
  const active = describeMatrixCell({
    from: model, to: store, consumer: "model", provider: "store",
    route: { count: 4 }, grant: true, finding: true,
    sites: { covered: 3, undecided: 1 }, verified: true, peak: 8,
    inPublishedPath: true, formatCount: importCount,
  });
  assert.ok(active);
  assert.equal(active.internal, false);
  assert.equal(active.uncertain, true);
  assert.equal(active.inPublishedPath, true);
  assert.equal(active.intensity, "50%");
  assert.match(active.label, /4 imports/);
  assert.match(active.label, /reported violation/);
  assert.match(active.label, /in published dependency path/);
  assert.match(active.label, /Access sites · 3 covered · 1 undecided/);

  // Unverified cell (total_violations === null) never claims access sites or uncertainty.
  const unverified = describeMatrixCell({
    from: model, to: store, consumer: "model", provider: "store",
    route: { count: 2 }, grant: false, finding: false,
    sites: { covered: 1, undecided: 2 }, verified: false, peak: 4,
    inPublishedPath: false, formatCount: importCount,
  });
  assert.ok(unverified);
  assert.equal(unverified.uncertain, false);
  assert.doesNotMatch(unverified.label, /Access sites/);

  // Internal cells and zero-peak snapshots omit intensity styling.
  const internalCell = describeMatrixCell({
    from: model, to: model, consumer: "model", provider: "model",
    route: { count: 1 }, grant: false, finding: false,
    sites: undefined, verified: false, peak: 0,
    inPublishedPath: false, formatCount: importCount,
  });
  assert.ok(internalCell);
  assert.equal(internalCell.internal, true);
  assert.equal(internalCell.intensity, undefined);
  assert.match(internalCell.label, /1 import · internal/);

  const zeroPeak = describeMatrixCell({
    from: model, to: store, consumer: "model", provider: "store",
    route: { count: 1 }, grant: false, finding: false,
    sites: undefined, verified: false, peak: 0,
    inPublishedPath: false, formatCount: importCount,
  });
  assert.ok(zeroPeak);
  assert.equal(zeroPeak.intensity, undefined);

  // Missing component keys fall back to axis labels in the description.
  const fallbackLabel = describeMatrixCell({
    from: model, to: store, consumer: null, provider: null,
    route: { count: 1 }, grant: false, finding: false,
    sites: undefined, verified: false, peak: 4,
    inPublishedPath: false, formatCount: importCount,
  });
  assert.ok(fallbackLabel);
  assert.match(fallbackLabel.label, /^model → store · 1 import/);
});

test("canInspectComponentStep rejects module-level endpoints and unknown keys", () => {
  const known = new Set(["model", "store"]);
  assert.equal(canInspectComponentStep(known, "model", "store"), true);
  assert.equal(canInspectComponentStep(known, "shop.model.entities", "shop.store.repository"), false);
  assert.equal(canInspectComponentStep(known, "model", "shop.store.repository"), false);
  assert.equal(canInspectComponentStep(known, "cli", "store"), false);
  assert.equal(canInspectComponentStep(new Set(), "model", "store"), false);
});

test("pairKey and pathsForPair enforce strict direction and never infer cycles", () => {
  assert.notEqual(pairKey("a", "b"), pairKey("b", "a"));
  assert.deepEqual(pathsForPair([cycleFinding], "model", "store").map(f => f.id), ["F-CYCLE-1"]);
  assert.deepEqual(pathsForPair([cycleFinding], "store", "model").map(f => f.id), ["F-CYCLE-1"]);
  assert.equal(hasDirectedPathStep([cycleFinding], "model", "eval"), false);
  assert.equal(hasDirectedPathStep([], "model", "store"), false);

  const oneWay: VerificationFinding = {
    id: "F-ONE-WAY",
    rule: "FORBIDDEN",
    status: "FAIL",
    cause: "forbidden edge",
    path: [{ from: "cli", to: "store" }],
  };
  assert.equal(hasDirectedPathStep([oneWay], "cli", "store"), true);
  assert.equal(hasDirectedPathStep([oneWay], "store", "cli"), false);
  assert.equal(hasDirectedPathStep([oneWay], null, "store"), false);
});

test("decodeAtlas validates snapshot, endpoints, and zero-count routes strictly", () => {
  const base = {
    snapshot: "snap-1",
    line_limit: 500,
    hidden_test_paths: 0,
    partial_scope: false,
    capped_evidence: false,
    total_violations: 1,
    total_gaps: 0,
    total_window_violations: 0,
    components: [
      { id: "c:a", label: "a", part: "p", layer: null, module_count: 1, physical_lines: 10, unmeasured_modules: 0 },
      { id: "c:b", label: "b", part: "p", layer: null, module_count: 1, physical_lines: 20, unmeasured_modules: 0 },
    ],
    modules: [
      { id: "m:a", path: "a.py", parent: "c:a", part: "p", physical_lines: 10, window_violations: 0, gap_count: 0, window_lines: [], overview: { id: "g:a", label: "a" } },
      { id: "m:b", path: "b.py", parent: "c:b", part: "p", physical_lines: 20, window_violations: 0, gap_count: 0, window_lines: [], overview: { id: "g:b", label: "b" } },
    ],
    grants: [["c:a", "c:b"]],
    access_without_import_count: [{ source: "c:a", target: "c:b", covered: 0, undecided: 1 }],
    currents: [{ source: "c:a", target: "c:b", count: 2, covered: 1, undecided: 0 }],
    overview_imports: [{ source: "g:a", target: "g:b", count: 2 }],
    module_imports: [{ source: "m:a", target: "m:b", count: 2 }],
  };

  assert.equal(decodeAtlas(base, "snap-1").grants?.length, 1);
  assert.throws(() => decodeAtlas(base, "other-snap"), /Atlas cannot read/);
  assert.throws(() => decodeAtlas({ ...base, grants: [["c:a", "c:missing"]] }, "snap-1"), /Invalid Atlas route/);
  assert.throws(() => decodeAtlas({ ...base, currents: [{ source: "c:a", target: "c:missing", count: 1, covered: 0, undecided: 0 }] }, "snap-1"), /Invalid Atlas route/);
  assert.throws(() => decodeAtlas({ ...base, currents: [{ source: "c:a", target: "c:b", count: 0, covered: 0, undecided: 0 }] }, "snap-1"), /Invalid Atlas route/);
  assert.throws(() => decodeAtlas({ ...base, overview_imports: [{ source: "g:a", target: "g:missing", count: 1 }] }, "snap-1"), /Invalid overview endpoint/);
  assert.throws(() => decodeAtlas({ ...base, module_imports: [{ source: "m:a", target: "m:missing", count: 1 }] }, "snap-1"), /Invalid module import endpoint/);
});

const mapReply = (snapshot: string): MapResponse => ({
  snapshot, parent: "system", view: "components", items: [], groups: [], scope_chain: [], stubs: [], edges: [],
  scope_counts: {
    internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
    external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
  },
  next_cursor: null, total: 0, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
});

const studioItems = new Map<string, StudioItem>([
  ["component:model", { id: "component:model", name: "model", kind: "component", parent: "system" }],
  ["component:store", { id: "component:store", name: "store", kind: "component", parent: "system" }],
  ["component:cli", { id: "component:cli", name: "cli", kind: "component", parent: "system" }],
]);

test("component-cycle path step keeps originating finding and snapshot alongside step endpoints", () => {
  const cycleRow: VerificationFinding = {
    id: "F-CYCLE-1",
    rule: "CYCLES",
    status: "FAIL",
    source_component: null,
    target_component: null,
    source_element: null,
    target_element: null,
    source_module_element: null,
    source: "model -> store",
    target: "model",
    cause: "dependency cycle",
    evidence: ["EVD-CYCLE"],
    locations: [],
    guidance: "Break the cycle.",
    from_declared_reach: false,
    path: [
      { from: "model", to: "store", imports: 2, locations: [{ path: "src/model.rs", line: 10 }] },
      { from: "store", to: "model", possible: true, imports: 1 },
    ],
  };

  const ctx = relationshipContextFromPair(
    { consumer: "model", provider: "store", snapshot: "s1", finding: cycleRow },
    studioItems,
  );
  assert.equal(ctx.consumer, "model");
  assert.equal(ctx.provider, "store");
  assert.equal(ctx.sourceComponentId, "component:model");
  assert.equal(ctx.targetComponentId, "component:store");
  assert.deepEqual(ctx.focus, { snapshot: "s1", finding: cycleRow });
  assert.deepEqual(Object.keys(ctx.focus ?? {}).sort(), ["finding", "snapshot"]);

  const ready = finishScope(beginScope(initialScope(), system), 1, mapReply("s1"));
  const chosen = choose(ready, null, { relationshipContext: ctx });
  assert.deepEqual(chosen.relationshipContext?.focus, { snapshot: "s1", finding: cycleRow });

  // Indirect finding hop must not leak the finding's unrelated endpoint element ID onto the clicked step.
  const indirect: VerificationFinding = {
    ...cycleRow,
    id: "F-INDIRECT-1",
    rule: "FORBIDDEN",
    source_component: "cli",
    target_component: "store",
    source_element: "component:cli",
    target_element: "component:store",
    source: "cli",
    target: "store",
    cause: "indirect forbidden dependency",
    path: [{ from: "cli", to: "model" }, { from: "model", to: "store" }],
  };
  const hopCtx = relationshipContextFromPair(
    { consumer: "cli", provider: "model", snapshot: "s1", finding: indirect },
    studioItems,
  );
  assert.equal(hopCtx.consumer, "cli");
  assert.equal(hopCtx.provider, "model");
  assert.equal(hopCtx.sourceId, "component:cli");
  assert.equal(hopCtx.targetId, "component:model");
  assert.equal(hopCtx.focus?.finding, indirect);
});

test("ordinary matrix-cell selection stays pair-only", () => {
  const ctx = relationshipContextFromPair({ consumer: "model", provider: "store" }, studioItems);
  assert.equal(ctx.consumer, "model");
  assert.equal(ctx.provider, "store");
  assert.equal(ctx.focus, undefined);
});

test("two findings sharing a pair keep distinct identities and snapshot changes clear focus", () => {
  const first: VerificationFinding = {
    id: "F-PAIR-A",
    rule: "CYCLES",
    status: "FAIL",
    source_component: null,
    target_component: null,
    source_element: null,
    target_element: null,
    source_module_element: null,
    source: "model -> store",
    target: "model",
    cause: "dependency cycle",
    evidence: ["EVD-A"],
    locations: [],
    guidance: null,
    from_declared_reach: false,
    path: [{ from: "model", to: "store" }],
  };
  const second: VerificationFinding = {
    ...first,
    id: null,
    rule: "FORBIDDEN",
    cause: "second finding on same step",
    evidence: ["EVD-B"],
  };

  const ctxA = relationshipContextFromPair(
    { consumer: "model", provider: "store", snapshot: "s1", finding: first },
    studioItems,
  );
  const ctxB = relationshipContextFromPair(
    { consumer: "model", provider: "store", snapshot: "s1", finding: second },
    studioItems,
  );
  const ready = finishScope(beginScope(initialScope(), system), 1, mapReply("s1"));
  const chosenA = choose(ready, null, { relationshipContext: ctxA });
  const chosenB = choose(chosenA, null, { relationshipContext: ctxB });

  assert.equal(chosenA.relationshipContext?.focus?.finding, first);
  assert.equal(chosenB.relationshipContext?.focus?.finding, second);
  assert.notEqual(chosenA.relationshipContext?.focus?.finding, chosenB.relationshipContext?.focus?.finding);

  // Changing snapshot clears workspace focus and drops late clicks from the older snapshot.
  const rescan = beginScope(chosenB, system, undefined, null, true);
  assert.equal(finishScope(rescan, rescan.request, mapReply("s1")).relationshipContext, ctxB);
  const nextSnapshot = finishScope(rescan, rescan.request, mapReply("s2"));
  assert.equal(nextSnapshot.relationshipContext, null);
  assert.equal(choose(nextSnapshot, null, { relationshipContext: ctxB }), nextSnapshot);
});
