import assert from "node:assert/strict";
import { test } from "node:test";
import { isVerificationPage, joinRowParts } from "../../studio/src/api/studio-api-verification.js";
import {
  componentHasViolation,
  selectFindings,
  shownStatus,
  violatingPairs,
  type Verification,
  type VerificationFinding,
  type VerificationPage,
} from "../../studio/src/model/verification-model.js";

const finding = (id: string, rule: string, source: string | null, target: string | null): VerificationFinding => ({
  id, rule, status: "FAIL", source_component: source, target_component: target,
  source_element: source === null ? null : `component:${source}`,
  target_element: target === null ? null : `component:${target}`, source_module_element: null, source: `m.${source}`,
  target: target === null ? null : `m.${target}`, cause: "edge", evidence: ["e"], locations: [], guidance: null,
  from_declared_reach: false,
});

const verification: Verification = {
  kind: "current", mode: "verification", status: "FAIL", scope: "complete",
  revision: { git_head: "abc", dirty: false, contract_revision: "d" },
  counts: { PASS: 1, CONDITIONAL_PASS: 0, UNKNOWN: 1, FAIL: 1 },
  findings_count: 2, gaps_count: 1,
  findings: [finding("a", "R1", "core", "shell"), finding("b", "R2", "studio", null)],
  gaps: [{ id: "g", source: "collection", kind: "unresolved", rule: "R3", reason: "x", action: null }],
  unknown: [{ rule: "R3", why: "scope_incomplete", missing: "an import" }],
  premises: [],
  rules: [],
};
const page = (kind: VerificationPage["kind"], value: Verification | null = verification): VerificationPage =>
  ({ kind, verification: value, rationales: { R1: "why" }, next_cursor: null, identity_known: kind === "current", run_at: null, freshness: kind === "current" ? "fresh" : "stale" });

test("a FAIL and an UNKNOWN both show: the counts and the lists come from the result", () => {
  assert.equal(shownStatus(page("current")), "FAIL");
  assert.equal(verification.counts.FAIL, 1);
  assert.equal(verification.counts.UNKNOWN, 1);
  assert.deepEqual(verification.unknown.map(row => row.rule), ["R3"]);
});

test("the filters select the rows and add nothing", () => {
  assert.deepEqual(selectFindings(verification.findings, {}).map(row => row.id), ["a", "b"]);
  assert.deepEqual(selectFindings(verification.findings, { rule: "R2" }).map(row => row.id), ["b"]);
  assert.deepEqual(selectFindings(verification.findings, { component: "shell" }).map(row => row.id), ["a"]);
  assert.deepEqual(selectFindings(verification.findings, { status: "UNKNOWN" }), []);
});

test("a Discovery never reads PASS and draws no violation", () => {
  assert.equal(shownStatus(page("discovery", null)), null);
  assert.equal(violatingPairs(page("discovery", null)).size, 0);
});

test("a historical result shows its words but draws no violation in the current diagram", () => {
  assert.equal(shownStatus(page("historical")), "FAIL");
  assert.equal(violatingPairs(page("historical")).size, 0);
  assert.equal(componentHasViolation(page("historical"), "component:core"), false);
});

test("a current result draws the proven pairs only; a finding without both components draws none", () => {
  assert.deepEqual([...violatingPairs(page("current"))], ["component:core\u0000component:shell"]);
  assert.equal(componentHasViolation(page("current"), "component:studio"), true);
  assert.equal(componentHasViolation(page("current"), "component:browser"), false);
});

// A row over the byte budget of one answer comes in parts; the texts join to the row that the core published.
test("the parts of one big row join to the row, and the cursor is the one of the last answer", () => {
  const row = { rule: "COMPONENT-NO-CYCLES", evidence: Array.from({ length: 5 }, (_, index) => `EVD-${index}`) };
  const text = JSON.stringify(row);
  const answer = (offset: number, next: string | null, rows: unknown[]) =>
    ({ kind: "current", next_cursor: next, verification: { findings: rows, gaps: [] } });
  const first = answer(0, "0:20", [{ row_part: { offset: 0, text: text.slice(0, 20) } }]);
  const second = answer(20, null, [{ row_part: { offset: 20, text: text.slice(20) } }]);
  const joined = joinRowParts(first, [second]) as { next_cursor: unknown; verification: { findings: unknown[] } };
  assert.deepEqual(joined.verification.findings, [row]);
  assert.equal(joined.next_cursor, null);
  assert.equal(joinRowParts(answer(0, "3", [row]), []) !== null, true);
});

test("isVerificationPage accepts legacy snapshots marked historical with identity_known=false and rejects non-string contract_revision", () => {
  const legacy = {
    ...page("historical", { ...verification, kind: "historical", revision: { git_head: "abc", dirty: false, contract_revision: null } }),
    identity_known: false,
  };
  assert.equal(isVerificationPage(legacy), true);
  const bad = {
    ...legacy,
    verification: { ...legacy.verification, revision: { git_head: "abc", dirty: false, contract_revision: 123 } },
  };
  assert.equal(isVerificationPage(bad), false);
});
