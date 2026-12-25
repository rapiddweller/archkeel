import assert from "node:assert/strict";
import { test } from "node:test";
import { isLaterVerificationPage, isVerificationPage, joinRowParts } from "../../src/studio/src/api/studio-api-verification.js";
import {
  componentHasViolation,
  selectFindings,
  shownStatus,
  signatureEnforcement,
  violatingPairs,
  type Verification,
  type VerificationFinding,
  type VerificationPage,
} from "../../src/studio/src/model/verification-model.js";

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

test("violatingPairs uses accumulated findings across pages and stays empty for historical/discovery", () => {
  const pageTwoFinding = finding("c", "R3", "api", "store");
  const allFindings = [...verification.findings, pageTwoFinding];
  assert.deepEqual(
    [...violatingPairs(page("current"), allFindings)],
    ["component:core\u0000component:shell", "component:api\u0000component:store"],
  );
  assert.equal(violatingPairs(page("historical"), allFindings).size, 0);
  assert.equal(violatingPairs(page("discovery", null), allFindings).size, 0);
});

test("signatureEnforcement reads explicit signature_conformity rule or contract-hygiene hold across accumulated rows", () => {
  assert.match(signatureEnforcement(null), /Not enforced: no verification result/);
  assert.match(signatureEnforcement(page("discovery", null)), /Not enforced: no verification result/);
  assert.match(signatureEnforcement(page("current")), /Not established/);

  // Accumulated rows from later pages supply an explicit signature_conformity rule verdict.
  const withRule = signatureEnforcement(page("current"), {
    rules: [{ id: "SIG-CONF", kind: "signature_conformity", status: "PASS", rationale: "Check signatures." }],
    gaps: [],
  });
  assert.equal(withRule, "SIG-CONF: PASS (signature_conformity rule).");

  // Explicit published contract-hygiene gap kind (source === "contract") explains non-enforcement.
  const withHold = signatureEnforcement(page("current"), {
    rules: [],
    gaps: [{ id: "hygiene:s8", source: "contract", kind: "contract_hygiene_not_ported", rule: null, reason: "S8 held", action: null }],
  });
  assert.equal(withHold, "Not enforced: S8 held");

  // Negative control: a collection gap or prefix-alike kind is not misread as a contract-hygiene hold.
  const unrelated = signatureEnforcement(page("current"), {
    rules: [],
    gaps: [{ id: "g2", source: "collection", kind: "contract_hygiene_fake", rule: null, reason: "fake", action: null }],
  });
  assert.match(unrelated, /Not established/);
});

test("isVerificationPage validates authoritative rule counts and origins while keeping legacy snapshots valid", () => {
  const withAuthoritative = page("current", {
    ...verification,
    declared_rules_count: 5,
    builtin_checks_count: 2,
    evaluated_rules_count: 6,
    counts: { PASS: 2, CONDITIONAL_PASS: 1, UNKNOWN: 1, FAIL: 2 },
    // Paginated page carries only 1 row, proving counts are not derived from `rules.length`.
    rules: [{ id: "WINDOWS-ACCEPTED", kind: "windows_accepted", origin: "built_in", status: "CONDITIONAL_PASS", rationale: null }],
  });
  assert.equal(isVerificationPage(withAuthoritative), true);
  assert.equal(withAuthoritative.verification?.rules.length, 1);
  assert.equal(withAuthoritative.verification?.evaluated_rules_count, 6);

  // Legacy snapshot omitting the three new counts and `origin` stays accepted.
  const legacy = page("current", {
    ...verification,
    rules: [{ id: "R1", kind: "complete_requires", status: "PASS", rationale: null }],
  });
  assert.equal(isVerificationPage(legacy), true);

  // Negative controls: negative counts or unknown rule origins are rejected.
  assert.equal(
    isVerificationPage(page("current", { ...verification, declared_rules_count: -1 })),
    false,
  );
  assert.equal(
    isVerificationPage(page("current", { ...verification, builtin_checks_count: 1.5 })),
    false,
  );
  assert.equal(
    isVerificationPage({
      ...page("current"),
      verification: {
        ...verification,
        rules: [{ id: "R1", kind: "k", origin: "guessed", status: "PASS", rationale: null }],
      },
    }),
    false,
  );
});

test("source references must have one entry per canonical finding location", () => {
  const withLocation = {
    ...verification.findings[0],
    locations: [{ path: "écrit.py", line: 1, column: 0, end_line: 1 }],
  };
  const framed = (source_references: readonly (string | null)[]) =>
    page("current", { ...verification, findings: [{ ...withLocation, source_references }] });
  assert.equal(isVerificationPage(framed(["indexed"])), true);
  assert.equal(isVerificationPage(framed([null])), true);
  assert.equal(isVerificationPage(framed([])), false);
});

test("isVerificationPage accepts the published gap split and rejects inconsistent totals", () => {
  const withSplit = { ...verification, gaps_count: 7, gap_breakdown: { collection: 5, contract: 2 } };
  assert.equal(isVerificationPage(page("current", withSplit)), true);
  assert.equal(isVerificationPage(page("current", { ...withSplit, gaps_count: 6 })), false);
  assert.equal(isVerificationPage(page("current", verification)), true);
});


test("gap source references align with their published locations, including unlinked places", () => {
  const accepts = (fields: Record<string, unknown>) => isVerificationPage(page("current", {
    ...verification, gaps: [{ ...verification.gaps[0], ...fields }],
  }));
  const places = [{ path: "item.rs", line: 12 }, { path: "item.rs", line: 14 }];
  assert.ok(accepts({}));
  assert.ok(accepts({ locations: places, source_references: [null, "ref"] }));
  assert.ok(!accepts({ locations: places, source_references: ["ref"] }));
  assert.ok(!accepts({ source_references: ["ref"] }));
});


test("target evidence is qualified by part and byte-paged independently of the verdict", () => {
  const evidence = { id: "E", part: "one", location: { path: "a.py", line: 4, reference: "ref" } };
  const hold = { fact_id: "I", part: "one", source: "app", evidence: [evidence], evidence_total: 1, evidence_truncated: false };
  const answer = (item: unknown, cursor: string | null) => ({ ...page("current"),
    target_holds: { total: 3, truncated: true, items: [item] }, next_cursor: cursor });
  const text = JSON.stringify(hold);
  const parts = [0, 20].map((offset, index) => answer({row_part: {offset, text: text.slice(offset, index ? undefined : 20)}}, index ? "1" : "0:20"));
  const joined = joinRowParts(parts[0], [parts[1]]);
  assert.deepEqual(joined, answer(hold, "1"));
  assert.ok(isVerificationPage(joined));
  assert.ok(!isVerificationPage(answer({ ...hold, part: "two" }, null)));
  assert.ok(isVerificationPage(answer({ ...hold, evidence: [{...evidence, part: null, location: null}] }, null)));
});

test("only the first page states the freshness; a page never passes as the other one", () => {
  const first = page("current");
  const { kind: _kind, freshness: _freshness, ...rest } = first;
  assert.ok(first.verification);
  const { kind: _verificationKind, ...body } = first.verification;
  const later = { ...rest, verification: body };
  assert.ok(isLaterVerificationPage(later));
  assert.ok(!isVerificationPage(later));
  assert.ok(!isLaterVerificationPage(first));
  assert.ok(!isLaterVerificationPage({ ...later, freshness: "fresh" }));
  assert.ok(!isLaterVerificationPage({ ...later, verification: null }));
});

test("coverage is separate from zero UNKNOWN rules, including missing stream evidence", () => {
  const snapshot = page("current");
  const measured = {
    ...verification, counts: { PASS: 1, CONDITIONAL_PASS: 0, FAIL: 1, UNKNOWN: 0 },
    coverage: [{ part: null, states: { source: "partial", windows: "complete", source_calls: "not_requested" } }],
    undecided_accesses: 22, undecided_evidence_ids: 19, shared_window_gap_ids: 1, applied_premises: 0,
    access_causes: [{ count: 22, example: { rule: "REQ", source_component: "client", target_component: "service",
      reason: "missing binding", evidence: ["E1"] }, locations: [{ path: "use.py", line: 11 }] }],
  };
  const valid = (fields: Record<string, unknown>) => isVerificationPage({ ...snapshot, verification: { ...measured, ...fields } });
  assert.equal(valid({}), true);
  assert.equal(valid({ coverage: [{ part: null, states: null }] }), true);
  assert.equal(valid({ coverage: [{ part: null, states: { source: "PASS" } }] }), false);
  assert.equal(valid({ undecided_accesses: -1 }), false);
  assert.equal(valid({ access_causes: [{ count: 22 }] }), false);
  assert.equal(valid({ gaps: [{ ...verification.gaps[0], affected_rules: [null] }] }), false);
});

test("the verification client checks every step in the published path before it reaches the matrix", () => {
  const step = { from: "store", to: "api", possible: true, imports: 1, locations: [{ path: "lib.rs", line: 42 }] };
  const pathPage = (path: unknown) => ({
    ...page("current"),
    verification: { ...verification, findings: [{ ...verification.findings[0], path }] },
  });
  assert.equal(isVerificationPage(pathPage([step])), true);
  assert.equal(isVerificationPage(pathPage([{from: "a", to: "b"}, {from: "b", to: "a"}])), true);
  assert.equal(isVerificationPage(pathPage([step, { ...step, to: null }])), false);
  assert.equal(isVerificationPage(pathPage([{ ...step, possible: 0 }])), false);
  assert.equal(isVerificationPage(pathPage([{ ...step, locations: [{ path: "lib.rs", line: "42" }] }])), false);
});
