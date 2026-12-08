import assert from "node:assert/strict";
import { test } from "node:test";
import {
  componentStatus,
  selectFindings,
  shownStatus,
  type VerificationResult,
} from "../../studio/src/model/verification-model.js";

const result: VerificationResult = {
  kind: "current",
  revision: "r1",
  scope: "complete",
  status: "FAIL",
  counts: { PASS: 1, CONDITIONAL_PASS: 0, UNKNOWN: 1, FAIL: 1 },
  findings: [
    { id: "a", rule: "R1", status: "FAIL", component: "core", cause: "edge", evidence: ["e1"], action: null },
    { id: "b", rule: "R2", status: "UNKNOWN", component: "shell", cause: "gap", evidence: [], action: "fix" },
    { id: "c", rule: "R1", status: "PASS", component: "studio", cause: "ok", evidence: [], action: null },
  ],
  gaps: [{ id: "g", rule: "R2", component: "shell", cause: "unresolved" }],
  premises: [],
};

test("a FAIL and an UNKNOWN both show in the findings", () => {
  assert.deepEqual(selectFindings(result, { status: "FAIL" }).map((f) => f.id), ["a"]);
  assert.deepEqual(selectFindings(result, { status: "UNKNOWN" }).map((f) => f.id), ["b"]);
  assert.equal(shownStatus(result), "FAIL");
});

test("the filters combine and an empty filter keeps every finding", () => {
  assert.equal(selectFindings(result, {}).length, 3);
  assert.deepEqual(selectFindings(result, { rule: "R1", component: "studio" }).map((f) => f.id), ["c"]);
  assert.deepEqual(selectFindings(result, { rule: "R9" }), []);
});

test("a discovery never reads PASS, whatever its words say", () => {
  const discovery: VerificationResult = { ...result, kind: "discovery", status: "PASS" };
  assert.equal(shownStatus(discovery), null);
  assert.equal(componentStatus(discovery, "studio"), "UNVERIFIED");
});

test("a component that no finding names is unverified, never PASS", () => {
  assert.equal(componentStatus(result, "studio"), "PASS");
  assert.equal(componentStatus(result, "core"), "FAIL");
  assert.equal(componentStatus(result, "shell"), "UNKNOWN");
  assert.equal(componentStatus(result, "browser"), "UNVERIFIED");
});
