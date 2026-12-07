import assert from "node:assert/strict";
import { test } from "node:test";
import { interfacesFromDocuments, typeText } from "../../studio/src/design/declared-v6.js";
import { verificationLabel } from "../../studio/src/design/contracts.js";
import { buildInterfaceLayout } from "../../studio/src/uml/uml-layout.js";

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
  // A name is no binding: `interface.operation` is `granted` (a declared dependency); only the published binding is `bound`.
  assert.deepEqual(calls.consumers, [
    { componentId: "component:app", basis: "granted", operationIds: ["component:api:calls.fetch"] },
    { componentId: "component:cli", basis: "bound", operationIds: ["component:api:calls.fetch"] },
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

// Only an Eval result per interface makes a card verified; none is published, so no projection may claim it.
test("a card without an Eval result never reads verified", () => {
  const { interfaces } = interfacesFromDocuments(new Map([["component:api", view(api)]]), [dependency]);
  assert.ok(interfaces.every(entry => entry.origin !== "verified"));
  for (const origin of ["declared", "proposed", "observed"] as const) {
    assert.equal(verificationLabel(origin), "not verified");
  }
});

const twin = (name: string) => ({ id: name, operations: [{ name: "fetch" }] });
const bare = { ...dependency, source: { id: "component:bare" }, through: ["fetch"] };

test("a bare operation name that two interfaces share is ambiguous; a unique bare name is only granted", () => {
  const shared = { ...api, provides: [twin("one"), twin("two")], types: [] };
  const { interfaces } = interfacesFromDocuments(new Map([["component:api", view(shared)]]), [bare]);
  assert.deepEqual(interfaces.map(entry => entry.consumers.map(consumer => consumer.basis)), [["ambiguous"], ["ambiguous"]]);
  const alone = { ...api, provides: [twin("one")], types: [] };
  const single = interfacesFromDocuments(new Map([["component:api", view(alone)]]), [bare]).interfaces;
  assert.deepEqual(single[0].consumers.map(consumer => consumer.basis), ["granted"]);
});

test("a provides or types that is no list is refused and named, not read as empty", () => {
  for (const key of ["provides", "types"]) {
    const { interfaces, skipped } = interfacesFromDocuments(new Map([["component:api", view({ ...api, [key]: {} })]]), []);
    assert.deepEqual(skipped.refused, [`component:api: ${key} is not a list`]);
    assert.equal(interfaces.length, key === "provides" ? 0 : 1);
  }
});

function drawing(through: string[]) {
  const owner = { id: "component:api", name: "api", kind: "component" };
  const consumer = { id: "component:app", name: "app", kind: "component" };
  const deps = [{ ...dependency, through, source: consumer, target: owner }];
  const [declared] = interfacesFromDocuments(new Map([["component:api", view(api)]]), deps).interfaces;
  return buildInterfaceLayout({ view: "interface", owner, members: [owner], context: [consumer], provider: owner,
    dependencies: deps, interfaces: [declared], contracts: new Map(), holds: [] } as never);
}

test("the drawing gives a socket for a bound grant and a dashed dependency for a name-only grant", () => {
  const bound = drawing(["pkg.api:fetch"]).lines.map(line => line.kind);
  assert.ok(bound.includes("socket") && !bound.includes("declared-dependency"));
  const named = drawing(["calls.fetch"]);
  const kinds = named.lines.map(line => line.kind);
  assert.ok(!kinds.includes("socket"), "a name is no binding");
  assert.equal(named.lines.find(line => line.kind === "declared-dependency")?.label, "granted, binding not proven");
});
