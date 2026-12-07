import assert from "node:assert/strict";
import { test } from "node:test";
import { interfacesFromDocuments, typeText } from "../../studio/src/design/declared-v6.js";

const api = {
  schema: "archkeel-contract-6", id: "api", responsibilities: ["Serve."],
  provides: [{
    id: "calls",
    operations: [{
      name: "fetch", binding: "pkg.api:fetch", async: true,
      signature: {
        parameters: [{ name: "cursor", type: { optional: "text" } }, { name: "limit", type: "int", omittable: true }],
        returns: { result: [{ list: "Page" }, "Failure"] },
      },
      errors: ["Failure"],
    }, { name: "ping" }],
  }],
  types: [
    { kind: "record", name: "Page", fields: [{ name: "rows", type: { list: "text" } }, { name: "next", type: "text", omittable: true }] },
    { kind: "enumeration", name: "Failure", values: ["Gone", { name: "Slow", fields: [{ name: "seconds", type: "int" }] }] },
    { kind: "record", name: "Unused", fields: [{ name: "x", type: "int" }] },
  ],
};
const view = (node: unknown, marker = "archkeel-contract-6") => ({ path: "api/.archkeel.json", marker, node });
const dependency = { edge: {}, source: { id: "component:app" }, target: { id: "component:api" }, through: ["calls.fetch", "other.x"], rationale: null };
const byBinding = { ...dependency, source: { id: "component:cli" }, through: ["pkg.api:fetch"] };
const unmatched = { ...dependency, source: { id: "component:other" }, through: ["elsewhere.op"] };

test("a marker-6 document gives its interface with signatures, errors, linked types and consumers", () => {
  const { interfaces, skipped } = interfacesFromDocuments(new Map([["component:api", view(api)]]), [dependency, byBinding, unmatched]);
  assert.deepEqual(skipped.refused, []);
  assert.equal(interfaces.length, 1);
  const [calls] = interfaces;
  assert.equal(calls.origin, "declared");
  const fetch = calls.operations[0];
  assert.deepEqual(fetch.parameters, [{ name: "cursor", type: "optional<text>" }, { name: "limit", type: "int" }]);
  assert.equal(fetch.returns, "result<list<Page>, Failure>");
  assert.deepEqual(fetch.errors, ["Failure"]);
  assert.equal(fetch.async, true);
  // An operation with no signature states no parameter and no return: nothing is invented.
  assert.deepEqual([calls.operations[1].parameters, calls.operations[1].returns], [[], null]);
  assert.deepEqual(calls.dataTypes.map(type => type.name), ["Page", "Failure"]);
  assert.deepEqual(calls.dataTypes[0].fields, [
    { name: "rows", type: "list<text>", omittable: false }, { name: "next", type: "text", omittable: true }]);
  assert.deepEqual(calls.dataTypes[1].values, ["Gone", "Slow(seconds)"]);
  // A grant matches by `interface.operation` or by the published binding; a grant that names neither gives no consumer.
  assert.deepEqual(calls.consumers, [
    { componentId: "component:app", basis: "requires-through", operationIds: ["component:api:calls.fetch"] },
    { componentId: "component:cli", basis: "requires-through", operationIds: ["component:api:calls.fetch"] },
  ]);
  assert.equal(calls.operations[0].id, "component:api:calls.fetch");
});

test("an entry that the schema refuses is named and not drawn; a marker-5 node is not read as marker 6", () => {
  const broken = { ...api, provides: [{ id: "calls", operations: [] }, ...api.provides], types: [{ kind: "record", name: "Bad" }] };
  const { interfaces, skipped } = interfacesFromDocuments(new Map([["component:api", view(broken)]]), []);
  assert.equal(interfaces.length, 1);
  assert.deepEqual(skipped.refused, ["component:api: a type", "component:api: an interface"]);
  assert.equal(interfacesFromDocuments(new Map([["component:api", view(api, "archkeel-contract-5")]]), []).interfaces.length, 0);
});

test("a type expression reads as text", () => {
  assert.equal(typeText({ tuple: ["a", { map: ["text", { optional: "b" }] }] }), "(a, map<text, optional<b>>)");
});
