import assert from "node:assert/strict";
import { test } from "node:test";
import { decodeComparison } from "../../src/studio/src/api/studio-api-comparison.js";

const emptyGroup = { count: 0, examples: [], truncated: false };
const emptySummary = {
  groups: 0,
  old_only_groups: 0,
  new_only_groups: 0,
  both_sides_groups: 0,
  old_only_findings: 0,
  new_only_findings: 0,
  both_sides_old_findings: 0,
  both_sides_new_findings: 0,
};

function basePayload(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    snapshot: "curr",
    previous_snapshot: "prev",
    status: "available",
    caution: "A missing ID does not prove a fix.",
    coverage_changed: false,
    gaps_changed: false,
    rule_holds_changed: false,
    engine_changed: false,
    contract_revision_changed: false,
    unmatched_old_count: 0,
    unmatched_new_count: 0,
    persisting_changed_count: 0,
    ambiguous_summary: emptySummary,
    newly_reported: emptyGroup,
    no_longer_reported: emptyGroup,
    persisting: emptyGroup,
    moved: emptyGroup,
    id_changed: emptyGroup,
    ambiguous_matches: emptyGroup,
    ...overrides,
  };
}

test("decodeComparison preserves moved, id_changed, evidence, locations, and ambiguous_matches", () => {
  const locOld = { path: "src/app/billing/pay.py", line: 5, column: 11, end_line: 5 };
  const locNew = { path: "src/app/billing/pay.py", line: 6, column: 11, end_line: 6 };
  const payload = basePayload({
    rule_holds_changed: true,
    contract_revision_changed: true,
    unmatched_new_count: 1,
    ambiguous_summary: {
      groups: 2,
      old_only_groups: 2,
      new_only_groups: 0,
      both_sides_groups: 0,
      old_only_findings: 2,
      new_only_findings: 0,
      both_sides_old_findings: 0,
      both_sides_new_findings: 0,
    },
    newly_reported: {
      count: 1,
      truncated: false,
      examples: [{
        id: "VIO-new",
        rule: "REQUIRES",
        source: "billing",
        target: "orders:Order.count",
        location: locNew,
        locations: [locNew, { path: "src/app/orders/records.py", line: 2 }],
        locations_count: 2,
        evidence: ["EVD-1"],
      }],
    },
    moved: {
      count: 1,
      truncated: false,
      examples: [{
        previous_id: "VIO-53f011dcf8dd74f9",
        current_id: "VIO-a7fb5686310feff6",
        rule: "REQUIRES",
        source: "app.billing.pay",
        target: "app.orders.records:uses:Order.count",
        cause: "dependency member access not granted",
        observed_binding: "app.orders.records:uses:Order.count",
        contract_declaration: "component:billing#requires.orders",
        previous_evidence: ["EVD-old"],
        current_evidence: ["EVD-new"],
        previous_location: locOld,
        current_location: locNew,
        previous_locations: [locOld],
        current_locations: [locNew],
        previous_locations_count: 1,
        current_locations_count: 1,
        location_changed: true,
        previous_enclosing_symbols: ["function:app.billing.pay.total"],
        current_enclosing_symbols: ["function:app.billing.pay.total"],
      }],
    },
    id_changed: {
      count: 1,
      truncated: false,
      examples: [{
        previous_id: "VIO-e726205155b97456",
        current_id: "VIO-eed1b432d355de78",
        rule: "REQUIRES",
        source: "app.billing.pay",
        target: "app.orders.records:uses:Order.credit",
        cause: "dependency member access not granted",
        previous_evidence: ["EVD-credit"],
        current_evidence: ["EVD-credit"],
        previous_location: locOld,
        current_location: locOld,
        previous_locations: [locOld],
        current_locations: [locOld],
        previous_locations_count: 1,
        current_locations_count: 1,
        location_changed: false,
        previous_enclosing_symbols: ["function:app.billing.pay.total"],
        current_enclosing_symbols: ["function:app.billing.pay.total"],
      }],
    },
    ambiguous_matches: {
      count: 2,
      truncated: false,
      examples: [
        {
          reason: "rule_unknown",
          reasons: ["rule_unknown"],
          rule: "REQUIRES",
          source: "app.billing.pay",
          target: "app.orders.records:uses:Order.count",
          cause: "dependency member access not granted",
          old_count: 1,
          new_count: 0,
          extra_old: 1,
          extra_new: 0,
          old_ids: ["VIO-a7fb5686310feff6"],
          new_ids: [],
          old_locations: [locNew],
          new_locations: [],
          previous_rule_status: "FAIL",
          current_rule_status: "UNKNOWN",
          unknown_kind: "no_receipt",
        },
        {
          reason: "rule_hold_changed",
          reasons: ["rule_hold_changed"],
          rule: "REQUIRES",
          source: "app.billing.pay",
          target: "app.orders.records:uses:Order.refund",
          old_count: 1,
          new_count: 0,
          extra_old: 1,
          extra_new: 0,
          old_ids: ["VIO-38b6f7472a3d2a4e"],
          new_ids: [],
          old_locations: [locOld],
          new_locations: [],
          previous_rule_hold_count: 0,
          current_rule_hold_count: 1,
        },
      ],
    },
  });

  const decoded = decodeComparison(payload, "curr", "prev");
  assert.equal(decoded.status, "available");
  assert.equal(decoded.moved.count, 1);
  assert.equal(decoded.moved.examples[0].location_changed, true);
  assert.equal(decoded.id_changed.count, 1);
  assert.equal(decoded.id_changed.examples[0].location_changed, false);
  assert.equal(decoded.newly_reported.examples[0].locations_count, 2);
  assert.deepEqual(decoded.newly_reported.examples[0].evidence, ["EVD-1"]);
  assert.equal(decoded.ambiguous_summary.old_only_findings, 2);
  assert.equal(decoded.ambiguous_matches.examples[0].unknown_kind, "no_receipt");
  assert.equal(decoded.ambiguous_matches.examples[1].current_rule_hold_count, 1);
  assert.equal(decoded.rule_holds_changed, true);
  assert.equal(decoded.contract_revision_changed, true);
  assert.equal(decoded.unmatched_new_count, 1);
});

test("decodeComparison rejects missing fields, mismatched counts, and wrong snapshot pairs", () => {
  assert.throws(() => decodeComparison(basePayload({ snapshot: "other" }), "curr", "prev"), /run pair changed/);
  assert.throws(() => decodeComparison(basePayload({ moved: undefined }), "curr", "prev"), /Invalid comparison/);
  assert.throws(() => decodeComparison(basePayload({ id_changed: undefined }), "curr", "prev"), /Invalid comparison/);
  assert.throws(() => decodeComparison(basePayload({ ambiguous_summary: { ...emptySummary, groups: 99 } }), "curr", "prev"), /Invalid comparison/);
  assert.throws(() => decodeComparison(basePayload({
    newly_reported: {
      count: 1,
      truncated: false,
      examples: [{
        id: "VIO-1",
        rule: "R",
        source: "a",
        target: null,
        location: { path: "a.py", line: 1 },
        locations: [{ path: "a.py", line: 1 }],
        locations_count: 2,
        evidence: [],
      }],
    },
  }), "curr", "prev"), /Invalid comparison/);
  const unavailable = decodeComparison({ snapshot: "curr", previous_snapshot: "prev", status: "not_available", reason: "none" }, "curr", "prev");
  assert.deepEqual(unavailable, { status: "not_available", reason: "none" });
});

test("decodeComparison accepts null invalid location entries in examples and truncated empty groups", () => {
  const payload = basePayload({
    newly_reported: {
      count: 1,
      truncated: false,
      examples: [{
        id: "VIO-badloc",
        rule: "REQUIRES",
        source: "billing",
        target: "orders:Order.count",
        location: { path: "a.py", line: 5 },
        locations: [{ path: "a.py", line: 5 }, null],
        locations_count: 2,
        evidence: ["EVD-b"],
      }],
    },
    no_longer_reported: { count: 3, examples: [], truncated: true },
  });
  const decoded = decodeComparison(payload, "curr", "prev");
  assert.equal(decoded.status, "available");
  assert.deepEqual(decoded.newly_reported.examples[0].locations, [{ path: "a.py", line: 5 }, null]);
  assert.equal(decoded.no_longer_reported.truncated, true);
  assert.equal(decoded.no_longer_reported.examples.length, 0);

  // Mismatched ambiguous_summary.groups vs ambiguous_matches.count is rejected.
  assert.throws(() => decodeComparison(basePayload({
    ambiguous_summary: { ...emptySummary, groups: 1, old_only_groups: 1, old_only_findings: 1 },
    ambiguous_matches: emptyGroup,
  }), "curr", "prev"), /Invalid comparison/);

  // Mismatched old_ids length vs old_count is rejected.
  assert.throws(() => decodeComparison(basePayload({
    ambiguous_summary: { ...emptySummary, groups: 1, old_only_groups: 1, old_only_findings: 1 },
    ambiguous_matches: {
      count: 1,
      truncated: false,
      examples: [{
        reason: "rule_unknown",
        reasons: ["rule_unknown"],
        rule: "REQUIRES",
        source: "a",
        target: null,
        old_count: 1,
        new_count: 0,
        extra_old: 1,
        extra_new: 0,
        old_ids: [],
        new_ids: [],
        old_locations: [null],
        new_locations: [],
      }],
    },
  }), "curr", "prev"), /Invalid comparison/);
});

test("decodeComparison preserves persisting observation deltas and rejects invalid delta shapes", () => {
  const payload = basePayload({
    persisting_changed_count: 1,
    persisting: {
      count: 2,
      truncated: false,
      examples: [
        {
          id: "VIO-limit",
          rule: "FILE-SIZE",
          source: "src/app/bill.py",
          target: null,
          location: null,
          locations: [],
          locations_count: 0,
          evidence: [],
          changed: true,
          changed_fields: ["value"],
          previous_values: { value: 3 },
          current_values: { value: 5 },
        },
        {
          id: "VIO-same",
          rule: "FILE-SIZE",
          source: "src/app/other.py",
          target: null,
          location: null,
          locations: [],
          locations_count: 0,
          evidence: [],
          changed: false,
        },
      ],
    },
  });
  const decoded = decodeComparison(payload, "curr", "prev");
  assert.equal(decoded.status, "available");
  assert.equal(decoded.persisting_changed_count, 1);
  assert.equal(decoded.persisting.examples[0].changed, true);
  assert.deepEqual(decoded.persisting.examples[0].previous_values, { value: 3 });
  assert.deepEqual(decoded.persisting.examples[0].current_values, { value: 5 });

  assert.throws(() => decodeComparison({ ...payload, persisting_changed_count: 3 }, "curr", "prev"), /Invalid comparison/);
  assert.throws(() => decodeComparison({
    ...payload,
    persisting: {
      count: 1,
      truncated: false,
      examples: [{
        id: "VIO-limit",
        rule: "FILE-SIZE",
        source: "src/app/bill.py",
        target: null,
        location: null,
        locations: [],
        locations_count: 0,
        evidence: [],
        changed: true,
        changed_fields: ["value"],
        current_values: { value: 5 },
      }],
    },
  }, "curr", "prev"), /Invalid comparison/);

  assert.throws(() => decodeComparison({
    ...payload,
    persisting: {
      count: 1,
      truncated: false,
      examples: [{
        id: "VIO-limit",
        rule: "FILE-SIZE",
        source: "src/app/bill.py",
        target: null,
        location: null,
        locations: [],
        locations_count: 0,
        evidence: [],
        changed: true,
        changed_fields: ["value", "value"],
        previous_values: { value: 3 },
        current_values: { value: 5 },
      }],
    },
  }, "curr", "prev"), /Invalid comparison/);
});
