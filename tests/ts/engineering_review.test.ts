import test from "node:test";
import assert from "node:assert/strict";
import { reviewSelection, relatedRules } from "../../src/studio/src/application/review-questions.js";

import { decodeQuestions, decodeHotspots } from "../../src/studio/src/api/studio-api-engineering.js";

const compare = { id: "Q02", title: "Dual authority", view: "Compare", principles: ["DRY"],
  ask: "Who owns this?", probe: "Compare both definitions", kinds: [], tools: ["source"] };
const catalog = { view: "catalog", snapshot: "s", truncated: false, next_cursor: null, total: 3,
  items: [compare, {...compare, id: "Q03", title: "Silent fallback", view: "Scenarios", principles: []},
    {...compare, id: "Q16", view: "Architecture", kinds: ["no_component_cycles"]}] };
const reviewQuestions = decodeQuestions(catalog, "s");

test("reject incomplete guides, mixed snapshots and wrong ranking units", () => {
  assert.throws(() => decodeQuestions({...catalog, truncated: true}, "s"));
  assert.throws(() => decodeQuestions(catalog, "other"));
  const ranking = { ...catalog, view: "surface", total: 1, partial_scope: false, verified: false,
    capped_evidence: false, freshness: "fresh", unlocated: null, unavailable: 0,
    items: [{component: "a", count: 1, lower_bound: true}] };
  assert.deepEqual(decodeHotspots(ranking, "s", "surface"), ranking);
  assert.throws(() => decodeHotspots(ranking, "s", "dependencies"));
  const invented = {...ranking.items[0], rule: "FAKE", source_reference: "x"};
  assert.throws(() => decodeHotspots({...ranking, items: [invented]}, "s", "surface"));
  const pair = {consumer: "A", provider: "B", count: 2, covered: 1, undecided: 1};
  assert.throws(() => decodeHotspots({...ranking, view: "dependencies", items: [pair]}, "s", "dependencies"));
  assert.throws(() => decodeHotspots(ranking, "other", "surface"));
  assert.throws(() => decodeHotspots({...ranking, view: "findings"}, "s", "findings"));
});

test("combine principle, topic and primary view", () => {
  assert.deepEqual(reviewSelection(reviewQuestions, "DRY", "", "Compare"), [compare]);
  assert.deepEqual(reviewSelection(reviewQuestions, "", "q16", "").map(row => row.id), ["Q16"]);
  assert.deepEqual(reviewSelection(reviewQuestions, "", "fallback", "Scenarios").map(row => row.id), ["Q03"]);
  assert.deepEqual(reviewSelection(reviewQuestions, "DRY", "q16", "Interfaces"), []);
});

test("use the published rule kind, never a project rule name or the absence of a match", () => {
  const cycle = reviewQuestions.find(row => row.id === "Q16")!;
  const actual = {kind: "no_component_cycles", id: "MY-CHECK", status: "UNKNOWN" as const, rationale: null};
  const decoy = {...actual, kind: "file_size", id: "CYCLES", status: "FAIL" as const};
  assert.deepEqual(relatedRules(cycle, [decoy, actual]), [actual]);
  assert.deepEqual(relatedRules(cycle, []), []);
  assert.deepEqual(relatedRules(reviewQuestions.find(row => row.id === "Q02")!, [actual]), []);
});
