import assert from "node:assert/strict";
import { test } from "node:test";
import { attributeCoverage } from "../../src/studio/src/inspector/ObservedSurfaceModel.js";
import { isItem } from "../../src/studio/src/api/studio-api-records.js";
import { fetchAggregate, fetchEvidence } from "../../src/studio/src/api/studio-api.js";

test("relationship members and source sites must belong to the selected snapshot", async (t) => {
  const edge = {
    id: "import:1", source: "module:a", target: "module:b", kind: "import_site",
    resolution: "local", scope_class: "internal", origin: "observed_static", drawn: true,
  };
  const page = { items: [], next_cursor: null, total: 0 };
  let snapshot = "selected";
  t.mock.method(globalThis, "fetch", async (input: string) => {
    const path = new URL(input, "http://localhost").pathname;
    return Response.json(path.endsWith("/relations")
      ? { ...page, snapshot, origin_counts: [] }
      : { ...page, snapshot, relation: edge, evidence_total: 0, evidence_truncated: false });
  });
  const members = () => fetchAggregate("aggregate:ab", 20, null, "selected");
  const sites = () => fetchEvidence(edge.id, 20, undefined, "selected");
  assert.deepEqual((await members()).items, []);
  assert.deepEqual((await sites()).items, []);
  snapshot = "replacement";
  await assert.rejects(members, /Invalid aggregate reply/);
  await assert.rejects(sites, /Invalid evidence reply/);
});

test("fields accept published source sites and keep older fields without source", () => {
  const item = { id: "type:Order", name: "Order", kind: "class" };
  const site = { path: "models.py", line: 12, evidence_id: "field-site", reference: "ref" };
  const field = { name: "total", annotation: "int", declaration_evidence: [site] };
  assert.ok(isItem({ ...item, attributes: [field, { name: "quantity" }] }));
  assert.ok(isItem(item));
  assert.ok(isItem({ ...item, member_inventories: [{ kind: "method", definition_ids: ["method-id"] }] }));
  assert.equal(isItem({ ...item, member_inventories: [{ kind: "method", definition_ids: [42] }] }), false);
  assert.equal(isItem({ ...item, attributes: [{ ...field, declaration_evidence: [{ ...site, line: 0 }] }] }), false);
  assert.equal(isItem({ ...item, attributes: [{ ...field, declaration_evidence: [{ path: "models.py", line: 12 }] }] }), false);
});

test("the field list uses the attribute inventory independently of methods and legacy flags", () => {
  const item = { id: "type:R", name: "R", kind: "class", members_complete: true };
  const partial = { schema_version: "1.0.0", kind: "attribute", status: "partial", definition_ids: ["field"], reason: null };
  const method = { ...partial, kind: "method", status: "complete" };
  assert.equal(attributeCoverage({ ...item, member_inventories: [method, partial] }), "partial");
  assert.equal(attributeCoverage({ ...item, member_inventories: [{ ...partial, status: "complete" }] }), "complete");
  assert.equal(attributeCoverage({ ...item, member_inventories: [{ ...partial, reason: "dynamic members" }] }), "partial · dynamic members");
  assert.equal(attributeCoverage(item), "UNKNOWN");
  assert.equal(attributeCoverage({ ...item, member_inventories: [method] }), "UNKNOWN");
  assert.equal(attributeCoverage({ ...item, member_inventories: [partial, partial] }), "UNKNOWN");
  assert.equal(attributeCoverage({ ...item, member_inventories: [{ ...partial, status: "unknown" }] }), "UNKNOWN");
});
