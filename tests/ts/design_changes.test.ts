import assert from "node:assert/strict";
import { test } from "node:test";
import { compareDesign } from "../../src/studio/src/application/design-changes.js";
import type { ContractTree } from "../../src/studio/src/model/contract-edit-model.js";

function tree(revision: string, documents: ContractTree["documents"]): ContractTree {
  return { revision, documents, architecture_revision: revision, issues: [] };
}

const base = tree("v1", { a: { id: "store", layer: "core" }, b: { id: "api", requires: [{ component: "store", through: ["read"] }] }, c: { id: "old" } });
const next = tree("v2", { d: { id: "store", layer: "data" }, b: { id: "api", requires: [{ component: "store", through: ["write"] }] }, c: { id: "new" } });
const receipt = { client: "Ada", before: "v1", after: "v2", operation: "set_layer", component: "store" };

test("only stable component ids move and only changed dependencies get a mark", () => {
  const change = compareDesign(base, next);
  assert.deepEqual(change.items.map(({ id, kind }) => [id, kind]), [["store", "moved"], ["api", "changed"], ["old", "removed"], ["new", "added"]]);
  assert.deepEqual(change.items[0].fields, [{ name: "layer", before: "core", after: "data" }]);
  assert.equal(change.links.get("component:api")?.get("component:store"), "changed");
  assert.equal(change.links.size, 1);
});

test("connections and unrelated receipts do not establish authorship", () => {
  assert.equal(compareDesign(base, next, [receipt]).receipt?.client, "Ada");
  for (const other of [{ ...receipt, before: "old" }, { ...receipt, after: "other" }]) {
    assert.equal(compareDesign(base, next, [other]).receipt, undefined);
  }
  assert.equal(compareDesign(base, next, [receipt, { ...receipt, client: "another" }]).receipt, undefined);
});

test("do not guess a move for ambiguous identities or claim a clean diff with reader issues", () => {
  const repeated = tree("v2", { a: { id: "store" }, b: { id: "store" } });
  assert.equal(compareDesign(base, repeated).available, false);
  assert.equal(compareDesign(base, { ...next, issues: ["missing"] }).available, false);
});
