import test from "node:test";
import assert from "node:assert/strict";
import { reviewQuestions, reviewSelection, relatedRules } from "../../src/studio/src/application/review-questions.js";

test("filter the review by principle, topic and primary view without duplicating questions", () => {
  const ids = reviewQuestions.map(row => row.id).sort();
  assert.deepEqual(ids, Array.from({length: 24}, (_, i) => "Q" + String(1 + i).padStart(2, "0")));
  assert.deepEqual(reviewSelection("DRY", "", "Compare").map(row => row.id), ["Q02", "Q08"]);
  assert.deepEqual(reviewSelection("", "q21", "").map(row => row.id), ["Q21"]);
  assert.deepEqual(reviewSelection("", "fallback", "Scenarios").map(row => row.id), ["Q03"]);
  assert.deepEqual(reviewSelection("SPOT", "q21", "Interfaces"), []);
});

test("use the published rule kind, never a project rule name or the absence of a match", () => {
  const cycle = reviewQuestions.find(row => row.id === "Q16")!;
  const actual = {kind: "no_component_cycles", id: "MY-CHECK", status: "UNKNOWN" as const, rationale: null};
  const decoy = {...actual, kind: "file_size", id: "CYCLES", status: "FAIL" as const};
  assert.deepEqual(relatedRules(cycle, [decoy, actual]), [actual]);
  assert.deepEqual(relatedRules(cycle, []), []);
  assert.deepEqual(relatedRules(reviewQuestions.find(row => row.id === "Q02")!, [actual]), []);
});
