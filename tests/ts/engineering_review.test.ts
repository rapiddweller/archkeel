import test from "node:test";
import assert from "node:assert/strict";
import { reviewSelection, relatedRules } from "../../src/studio/src/application/review-questions.js";

import { decodeBasis, decodeQuestions, decodeHotspots } from "../../src/studio/src/api/studio-api-engineering.js";

const compare = { id: "Q02", title: "Dual authority", view: "Explore", principles: ["DRY"],
  method: "Review", evidence: "Both policies",
  ask: "Who owns this?", probe: "Compare both definitions", kinds: [], tools: ["source"] };
const catalog = { view: "catalog", snapshot: "s", truncated: false, next_cursor: null, total: 3,
  items: [compare, {...compare, id: "Q03", title: "Silent fallback", view: "Scenarios", principles: []},
    {...compare, id: "Q16", view: "Architecture", kinds: ["no_component_cycles"]}] };
const reviewQuestions = decodeQuestions(catalog, "s");

test("reject incomplete guides, mixed snapshots and wrong ranking units", () => {
  assert.throws(() => decodeQuestions({...catalog, truncated: true}, "s"));
  assert.throws(() => decodeQuestions({...catalog, total: 1, items: [{...compare, evidence: null}]}, "s"));
  assert.throws(() => decodeQuestions(catalog, "other"));
  const ranking = { ...catalog, view: "surface", total: 1, partial_scope: false, verified: false,
    capped_evidence: false, freshness: "fresh", unlocated: null, unavailable: 0,
    items: [{component: "a", count: 1, level: "normal", lower_bound: true}] };
  assert.deepEqual(decodeHotspots(ranking, "s", "surface"), ranking);
  assert.throws(() => decodeHotspots(ranking, "s", "dependencies"));
  const invented = {...ranking.items[0], rule: "FAKE", source_reference: "x"};
  assert.throws(() => decodeHotspots({...ranking, items: [invented]}, "s", "surface"));
  assert.throws(() => decodeHotspots(ranking, "other", "surface"));
  assert.throws(() => decodeHotspots({...ranking, view: "findings"}, "s", "findings"));
});

test("only file findings can carry a source reference and an unlocated count", () => {
  const file = {path: "src/handler.scala", count: 2, id: null, module: "module:handler",
    rule: "BOUNDARY", cause: "private import", status: "FAIL", line: 12, source: "app",
    target: "store", question_ids: ["Q09"], source_reference: "L12"};
  const result = {snapshot: "s", view: "findings", verified: true, partial_scope: false, capped_evidence: false,
    freshness: "fresh", total: 1, truncated: false, next_cursor: null, unlocated: 1, unavailable: null,
    check_status_counts: {FAIL: 1}, items: [file]};
  assert.deepEqual(decodeHotspots(result, "s", "findings"), result);
  assert.throws(() => decodeHotspots({...result, check_status_counts: {UNKNOWN: -1}}, "s", "findings"));
  assert.throws(() => decodeHotspots({...result, verified: false}, "s", "findings"));
  assert.throws(() => decodeHotspots({...result, items: [{...file, lower_bound: true}]}, "s", "findings"));
  assert.throws(() => decodeHotspots({...result, items: [{...file, line: null}]}, "s", "findings"));
});

test("coupling and pair rows retain their own units in Discovery", () => {
  const module = {path: "src/handler.scala", module: "module:handler", component: null, part: null,
    count: 5, lower_bound: true, level: "critical"};
  const coupling = {snapshot: "s", view: "coupling", verified: false, partial_scope: true,
    capped_evidence: false, freshness: "unknown", unlocated: null, unavailable: 3, total: 1,
    truncated: false, next_cursor: null, items: [module]};
  assert.deepEqual(decodeHotspots(coupling, "s", "coupling"), coupling);
  for (const extra of [{covered: 3}, {level: "unclear"}, {provider: "A"}]) {
    assert.throws(() => decodeHotspots({...coupling, items: [{...module, ...extra}]}, "s", "coupling"));
  }
  const route = {consumer: "A", provider: "B", count: 5, covered: null, undecided: null};
  const pairs = {...coupling, view: "dependencies", unavailable: null, items: [route]};
  assert.deepEqual(decodeHotspots(pairs, "s", "dependencies"), pairs);
  const decided = {...pairs, items: [{...route, covered: 1, undecided: 0}]};
  assert.throws(() => decodeHotspots(decided, "s", "dependencies"));
  const verified = {...decided, verified: true};
  assert.deepEqual(decodeHotspots(verified, "s", "dependencies"), verified);
  assert.throws(() => decodeHotspots({...pairs, unlocated: 1}, "s", "dependencies"));
  assert.throws(() => decodeHotspots({...pairs, items: [{...route, lower_bound: true}]}, "s", "dependencies"));
});

test("combine principle, topic and primary view", () => {
  assert.deepEqual(reviewSelection(reviewQuestions, "DRY", "", "Explore"), [compare]);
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

test("An unavailable measurement is distinct from an empty page or a stale response", () => {
  const absent = { snapshot: "s", status: "not_available", reason: "no component ownership" };
  assert.deepEqual(decodeHotspots(absent, "s", "surface"), { reason: absent.reason });
  assert.throws(() => decodeHotspots(absent, "other", "surface"));
});

test("a zero-hit component keeps its denominator and the rule rationale", () => {
  const response = { snapshot: "s", view: "contract", untrusted: true, documents_available: false,
    freshness: "unknown", verification_evidence_present: true, total: 1, truncated: false, next_cursor: null,
    items: [{ kind: "engineering coverage", rule: "SIZE", complete: true, files_selected: 2, files_read: 2,
      files_unattributed: 1, component_files: 0, component_proven: false }] };
  const decoded = decodeBasis({ ...response, rationales: { SIZE: "Limit lines." } }, "s", "engineering");
  assert.deepEqual(decoded.rationales, { SIZE: "Limit lines." });
  assert.equal(decoded.items[0].component_files, 0);
  assert.equal(decoded.items[0].component_proven, false);
  assert.deepEqual(decodeBasis(response, "s", "engineering").rationales, {});
  assert.throws(() => decodeBasis({ ...response, rationales: { SIZE: 1 } }, "s", "engineering"));
  assert.throws(() => decodeBasis({ ...response, items: [{ ...response.items[0], files_read: -1 }] }, "s", "engineering"));
});

test("contract evidence keeps engineering holds, coverage and source references without a verdict", () => {
  const unavailable = { kind: "reply_refused", reason: "Missing input.", gap_ids: [] };
  const response = { snapshot: "s", view: "contract", untrusted: true, documents_available: false,
    freshness: "unknown", verification_evidence_present: true, items: [], total: 0,
    truncated: false, next_cursor: null };
  assert.equal(decodeBasis(response, "s").engineeringUnavailable, undefined);
  assert.deepEqual(decodeBasis({ ...response, engineering_unavailable: unavailable }, "s").engineeringUnavailable, unavailable);
  const coverage = { kind: "engineering coverage", rule: "getattr", complete: false };
  const hold = { ...coverage, kind: "engineering hold", hold_kind: "other", reason: "Missing input.", gap_ids: ["G"] };
  const site = { ...coverage, kind: "engineering observation", locations: [{ path: "m.py", line: 1 }],
    source_references: ["L1"], fact_ids: ["F"], evidence: ["E"] };
  const page = { ...response, items: [coverage, hold, site], total: 4, truncated: true, next_cursor: "page2" };
  const decoded = decodeBasis(page, "s", "engineering");
  assert.deepEqual(decoded.items, [coverage, hold, site]);
  assert.equal(decoded.next, "page2");
  assert.equal(decoded.total, 4);
  assert.throws(() => decodeBasis({ ...page, items: [] }, "s", "engineering"));
  assert.throws(() => decodeBasis({ ...response, total: 4 }, "s", "engineering"));
  assert.throws(() => decodeBasis({ ...page, items: [{ ...site, locations: [] }] }, "s"));
  assert.throws(() => decodeBasis({ ...page, items: [{ ...site, status: "PASS" }] }, "s"));
  assert.throws(() => decodeBasis({ ...page, items: [{ ...coverage, complete: undefined }] }, "s"));
  assert.throws(() => decodeBasis({ ...page, items: [{ kind: "rule", rule: "R", status: "FAIL" }] }, "s", "engineering"));
});
