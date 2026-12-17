import assert from "node:assert/strict";
import { test } from "node:test";
import { interfacesFromDocuments, typeText } from "../../src/studio/src/design-interface/declared-interfaces.js";
import { verificationLabel } from "../../src/studio/src/design-model/contracts.js";
import { typePresentation, signatureLine } from "../../src/studio/src/design-model/contracts.js";
import { interfaceModel } from "../../src/studio/src/inspector/design/view-model.js";
import { buildInterfaceLayout } from "../../src/studio/src/uml/uml-layout.js";

const api = {
  schema: "archkeel-contract-6", id: "api", responsibilities: ["Serve."],
  provides: [{
    id: "calls",
    operations: [{
      name: "fetch", binding: "pkg.api:fetch", async: true,
      signature: {
        parameters: [{ name: "cursor", type: { optional: "text" } }, { name: "limit", type: "int", omittable: true }, { name: "shared", type: "model.Shared" }],
        returns: { result: [{ list: "Page" }, "Failure"] },
      },
      errors: ["Failure"],
    }, { name: "ping" }],
  }],
  types: [
    { kind: "record", name: "Page", fields: [{ name: "rows", type: { list: "text" } }, { name: "next", type: "text", omittable: true }],
      methods: [{ name: "size", signature: { parameters: [], returns: "int" }, lifecycle: "planned" }] },
    { kind: "enumeration", name: "Failure", values: ["Gone", { name: "Slow", fields: [{ name: "seconds", type: "int" }, { name: "why", type: { optional: "text" }, omittable: true }] }] },
    { kind: "record", name: "Unused", fields: [{ name: "x", type: "int" }] },
  ],
};
const model = { schema: "archkeel-contract-6", id: "model", responsibilities: ["Own types."],
  types: [{ kind: "record", name: "Shared", fields: [{ name: "id", type: "text" }] }] };
const view = (node: unknown) => ({ path: "api/.archkeel.json", node });
const grant = (component: string, through: string[]) => ({ component, rationale: "Use it.", through });
const consumer = (id: string, requires: unknown[]) => ({ schema: "archkeel-contract-6", id, responsibilities: ["Use."], requires });
const withModel = (node: unknown) => new Map([["component:api", view(node)], ["component:model", view(model)]]);
const documents = (...extra: [string, unknown][]) => new Map([["component:api", view(api)], ["component:model", view(model)],
  ...extra.map(([key, node]) => [key, { path: `${key}/.archkeel.json`, node }] as const)]);

test("a marker-6 document gives its interface with signatures, errors, linked types and consumers", () => {
  const { interfaces, skipped } = interfacesFromDocuments(documents(["component:app", consumer("app", [grant("api", ["calls.fetch"])])]));
  assert.deepEqual(skipped.refused, []);
  assert.equal(interfaces.length, 1);
  const [calls] = interfaces;
  assert.equal(calls.origin, "declared");
  const fetch = calls.operations[0];
  assert.deepEqual(fetch.parameters, [
    { name: "cursor", type: "optional<text>", omittable: false }, { name: "limit", type: "int", omittable: true },
    { name: "shared", type: "model.Shared", omittable: false }]);
  assert.equal(fetch.returns, "result<list<Page>, Failure>");
  assert.deepEqual(fetch.errors, ["Failure"]);
  assert.equal(fetch.async, true);
  // An operation with no signature states no parameter and no return: nothing is invented, and it says so.
  assert.deepEqual([calls.operations[1].parameters, calls.operations[1].returns, calls.operations[1].signatureStated], [[], null, false]);
  assert.equal(fetch.signatureStated, true);
  assert.equal(signatureLine(calls.operations[1]), "+ ping · signature not declared");
  assert.equal(signatureLine(fetch), "+ fetch(cursor: optional<text>, limit?: int, shared: model.Shared): result<list<Page>, Failure> throws Failure «async»");
  assert.deepEqual(calls.dataTypes.map(type => type.name), ["Shared", "Page", "Failure"]);
  // A type of another component resolves to its owner and shows the owner.
  assert.equal(calls.dataTypes[0].owner, "component:model");
  assert.equal(calls.dataTypes[0].qualifiedName, "component:model.Shared");
  assert.deepEqual(calls.dataTypes[1].fields, [
    { name: "rows", type: "list<text>", omittable: false }, { name: "next", type: "text", omittable: true }]);
  assert.deepEqual(typePresentation(calls.dataTypes[2]).members, ["Gone", "Slow(seconds: int, why?: optional<text>)"]);
  // The methods of a data type reuse the operation model; planned shows.
  assert.deepEqual(typePresentation(calls.dataTypes[1]).members.slice(-1), ["+ size(): int «planned»"]);
  // A grant whose reference resolves to one provider, interface and operation is a declared consumer.
  assert.deepEqual(calls.consumers, [
    { componentId: "component:app", basis: "declared", operationIds: ["component:api:calls.fetch"] },
  ]);
  assert.equal(calls.operations[0].id, "component:api:calls.fetch");
});

test("an entry that the schema refuses is named and not drawn; a view with no document draws nothing", () => {
  const broken = { ...api, provides: [{ id: "calls", operations: [] }, ...api.provides], types: [{ kind: "record", name: "Bad" }] };
  const { interfaces, skipped } = interfacesFromDocuments(withModel(broken));
  assert.equal(interfaces.length, 1);
  assert.deepEqual(skipped.refused, ["component:api: an interface", "component:api: a type"]);
  assert.equal(interfacesFromDocuments(new Map([["component:api", { path: "api/.archkeel.json", node: null }]])).interfaces.length, 0);
});

// Codex finding (#2506): a missing signature must not hide the errors that the contract does declare.
test("an operation with errors and no signature shows both the notice and the errors", () => {
  const bare = { ...api, provides: [{ id: "calls", operations: [{ name: "ping", async: true, errors: ["Failure"] }] }] };
  const [declared] = interfacesFromDocuments(withModel(bare)).interfaces;
  assert.equal(signatureLine(declared.operations[0]), "+ ping · signature not declared throws Failure «async»");
});

test("a type expression reads as text", () => {
  assert.equal(typeText({ tuple: ["a", { map: ["text", { optional: "b" }] }] }), "(a, map<text, optional<b>>)");
});

// Only an Eval result per interface makes a card verified; none is published, so no projection may claim it.
test("a card without an Eval result never reads verified", () => {
  const { interfaces } = interfacesFromDocuments(documents());
  assert.ok(interfaces.every(entry => entry.origin !== "verified"));
  for (const origin of ["declared", "proposed", "observed"] as const) {
    assert.equal(verificationLabel(origin), "not verified");
  }
});

test("a grant that resolves to no operation, or to none of one interface, gives no socket and is named", () => {
  for (const reference of ["calls.nope", "nope.fetch", "calls.fetch.extra"]) {
    const { interfaces, skipped } = interfacesFromDocuments(documents(["component:app", consumer("app", [grant("api", [reference])])]));
    assert.deepEqual(interfaces[0].consumers, [], reference);
    assert.equal(skipped.refused.length, 1, reference);
  }
  const lost = interfacesFromDocuments(documents(["component:app", consumer("app", [grant("elsewhere", ["calls.fetch"])])]));
  assert.deepEqual([lost.interfaces[0].consumers.length, lost.skipped.refused.length], [0, 1]);
});

test("a whole interface grants active operations and keeps explicit grants distinct", () => {
  const provider = { ...api, provides: [{ id: "calls", operations: [
    { name: "fetch" }, { name: "ping" }, { name: "later", lifecycle: "planned" },
  ] }] };
  const docs = new Map([
    ["component:api", view(provider)],
    ["component:app", view(consumer("app", [grant("api", ["calls", "calls.fetch"])]))],
    ["component:limited", view(consumer("limited", [grant("api", ["calls.fetch"])]))],
  ]);
  const { interfaces, skipped } = interfacesFromDocuments(docs);
  assert.deepEqual(skipped.refused, []);
  assert.deepEqual(interfaces[0].consumers, [
    { componentId: "component:app", basis: "declared", operationIds: ["component:api:calls.fetch", "component:api:calls.ping"] },
    { componentId: "component:limited", basis: "declared", operationIds: ["component:api:calls.fetch"] },
  ]);
});

test("type-only interfaces show exact members only for whole selectors and mark planned grants", () => {
  const provider = { ...api, provides: [
    { id: "identifiers", operations: [], uses: [
      { type: "FactId", members: ["as_str"] }, { type: "EvidenceId", members: ["as_str"] },
    ] },
    { id: "mixed", operations: [{ name: "read" }], uses: [{ type: "FactId", members: ["as_str"] }] },
  ] };
  const docs = new Map([
    ["component:api", view(provider)],
    ["component:whole", view(consumer("whole", [grant("api", ["identifiers", "mixed", "mixed.read"])]))],
    ["component:single", view(consumer("single", [grant("api", ["mixed.read"])]))],
    ["component:planned", view(consumer("planned", [{ ...grant("api", ["identifiers"]), lifecycle: "planned" }]))],
  ]);
  const { interfaces, skipped } = interfacesFromDocuments(docs);
  assert.deepEqual(skipped.refused, []);
  assert.deepEqual(interfaces[0].uses, provider.provides[0].uses);
  assert.equal(interfaces[0].proposal, false);
  assert.deepEqual(interfaces[0].consumers.map(entry => [entry.componentId, entry.members, entry.planned]), [
    ["component:whole", ["FactId.as_str", "EvidenceId.as_str"], undefined],
    ["component:planned", ["FactId.as_str", "EvidenceId.as_str"], true],
  ]);
  assert.deepEqual(interfaces[1].consumers.map(entry => [entry.componentId, entry.operationIds, entry.members]), [
    ["component:whole", ["component:api:mixed.read"], ["FactId.as_str"]],
    ["component:single", ["component:api:mixed.read"], undefined],
  ]);
});

test("a grant with the same reference twice is refused by the generated validator (uniqueItems, no require)", () => {
  const { skipped } = interfacesFromDocuments(documents(["component:app", consumer("app", [grant("api", ["calls.fetch", "calls.fetch"])])]));
  assert.deepEqual(skipped.refused, ["component:app: a grant"]);
});

test("a type reference that resolves to no declared type is named, not drawn as a card", () => {
  const lost = { ...api, provides: [{ id: "calls", operations: [{ name: "get", signature: { parameters: [], returns: "nowhere.Type" } }] }] };
  const { interfaces, skipped } = interfacesFromDocuments(new Map([["component:api", view(lost)]]));
  assert.deepEqual(interfaces[0].dataTypes, []);
  assert.deepEqual(skipped.refused, ["component:api: type nowhere.Type does not resolve to a declared type"]);
});

// Review finding (#2506): two documents with one id made the last one win and gave a false declared socket.
test("a contract id that two documents declare is no provider: no socket, no card, and it is named", () => {
  const copy = (key: string, node: unknown) => [key, { path: `${key}/.archkeel.json`, node }] as const;
  const twinApi = new Map([copy("component:api", api), copy("component:api2", api), copy("component:model", model),
    copy("component:app", consumer("app", [grant("api", ["calls.fetch"])]))]);
  const first = interfacesFromDocuments(twinApi);
  assert.deepEqual(first.interfaces.map(entry => entry.consumers.length), [0, 0]);
  assert.ok(first.skipped.refused.some(entry => entry.startsWith("contract id api is declared by component:api, component:api2")));
  assert.ok(first.skipped.refused.some(entry => entry.includes("grant api.calls.fetch does not resolve")));
  const twinModel = new Map([copy("component:api", api), copy("component:model", model), copy("component:model2", model)]);
  const second = interfacesFromDocuments(twinModel);
  assert.deepEqual(second.interfaces[0].dataTypes.map(type => type.name), ["Page", "Failure"], "no card for model.Shared");
  assert.ok(second.skipped.refused.includes("component:api: type model.Shared does not resolve to a declared type"));
});

test("a provides or types that is no list is refused and named, not read as empty", () => {
  for (const key of ["provides", "types"]) {
    const { interfaces, skipped } = interfacesFromDocuments(withModel({ ...api, [key]: {} }));
    assert.deepEqual(skipped.refused, [`component:api: ${key} is not a list`]);
    assert.equal(interfaces.length, key === "provides" ? 0 : 1);
  }
});

function drawing(requires: unknown[]) {
  const owner = { id: "component:api", name: "api", kind: "component" };
  const caller = { id: "component:app", name: "app", kind: "component" };
  const [declared] = interfacesFromDocuments(documents(["component:app", consumer("app", requires)])).interfaces;
  return buildInterfaceLayout({ view: "interface", owner, members: [owner], context: [caller], provider: owner,
    dependencies: [], interfaces: [declared], contracts: new Map(), holds: [] } as never);
}

test("the drawing gives a declared socket for a resolved grant and none for an unresolved one", () => {
  const resolved = drawing([grant("api", ["calls.fetch"])]).lines.map(line => line.kind);
  assert.ok(resolved.includes("socket"));
  assert.ok(!drawing([grant("api", ["calls.nope"])]).lines.some(line => line.kind === "socket"));
});

// Codex finding (#2502): the Inspector showed the signature without errors, async and omittable. One formatter serves both.
test("the Inspector shows the same signature as the card: errors, async, omittable, planned", () => {
  const owner = { id: "component:api", name: "api", kind: "component" };
  const [declared] = interfacesFromDocuments(documents()).interfaces;
  const scope = { view: "interface", owner, members: [owner], context: [], provider: owner, dependencies: [],
    interfaces: { state: "complete", items: [declared] }, contracts: new Map(), holds: [] } as never;
  const model = interfaceModel(scope, declared);
  const lines = model.operations.map(row => row.line);
  assert.deepEqual(lines, declared.operations.map(signatureLine));
  assert.match(lines[0], /limit\?: int/);
  assert.match(lines[0], /throws Failure «async»$/);
  assert.equal(lines[1], "+ ping · signature not declared");
});

test("an alias keeps the binding, an external type keeps its reference, and neither has members", () => {
  const types = [
    { kind: "alias", name: "XmlElement", binding: "pkg.xml:XmlElement" },
    { kind: "external", name: "PythonRandom", reference: "random:Random" },
  ];
  const declared = { ...api, types, provides: [{ id: "calls", operations: [{
    name: "read", signature: { parameters: [{ name: "node", type: "XmlElement" }], returns: "PythonRandom" },
  }] }] };
  const { interfaces, skipped } = interfacesFromDocuments(withModel(declared));
  assert.deepEqual(skipped.refused, []);
  const [alias, external] = interfaces[0].dataTypes;
  assert.equal(alias.kind, "alias");
  assert.equal(alias.binding, "pkg.xml:XmlElement");
  assert.equal(external.kind, "external");
  assert.equal(external.reference, "random:Random");
  assert.equal(external.binding, undefined);
  assert.equal(typePresentation(alias).caption, "XmlElement · pkg.xml:XmlElement");
  assert.equal(typePresentation(external).caption, "PythonRandom · random:Random");
  for (const type of [alias, external]) {
    assert.equal(type.planned, undefined);
    assert.deepEqual(typePresentation(type).members, []);
  }
  for (const extra of [{ lifecycle: "planned" }, { methods: [{ name: "read" }] }]) {
    const invalid = { ...declared, types: types.map(type => ({ ...type, ...extra })) };
    const rejected = interfacesFromDocuments(withModel(invalid));
    assert.deepEqual(rejected.interfaces[0].dataTypes, []);
    assert.deepEqual(rejected.skipped.refused, ["component:api: a type", "component:api: a type"]);
  }
});
