import assert from "node:assert/strict";
import { test } from "node:test";
import { fetchAggregate, fetchEvidence } from "../../studio/src/api/studio-api.js";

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
