import assert from "node:assert/strict";
import { test } from "node:test";
import { isItem } from "../../src/studio/src/api/studio-api-records.js";

test("search accepts native generic binding causes and rejects unknown causes", () => {
  const item = (cause: string) => ({
    id: "definition:createStore", name: "createStore", kind: "function",
    parameters: [{ name: "state", shape: {
      shape: "named", text: "S", binding: { binding: "unproven", cause },
    } }],
  });
  for (const cause of ["generic_parameter", "trait_self", "associated_type"]) {
    assert.equal(isItem(item(cause)), true);
  }
  assert.equal(isItem(item("unrecognized")), false);
});
