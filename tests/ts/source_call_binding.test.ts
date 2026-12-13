import assert from "node:assert/strict";
import { test } from "node:test";
import { isEdge } from "../../src/studio/src/api/studio-api-records.js";

test("source navigation preserves Core's binding witness without treating it as a resolved call", () => {
  const edge = { kind: "source_call", id: "site", source: "app.handler", target: "app.model", resolution: "candidate" };
  for (const binding of [{ kind: "module" }, { kind: "import", import_id: "IMP-a" }, { kind: "receiver", class_id: "CLS-c" }]) {
    assert.ok(isEdge({ ...edge, binding, trust: "linked" }));
    assert.ok(!isEdge({ ...edge, kind: "import", binding }));
  }
  for (const binding of [{ kind: "import" }, { kind: "receiver", class_id: null }, { kind: "dynamic" }]) {
    assert.ok(!isEdge({ ...edge, binding }));
  }
});
