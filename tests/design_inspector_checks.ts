// Checks of the design Inspector derivations on real Target replies. Run by test_design_inspector.py.
import assert from "node:assert/strict";
import test from "node:test";
import { interfaceItems, type DesignDependency, type DesignInterface, type DesignOperation, type DesignScope } from "../src/studio/src/design-model/contracts.js";
import type { StudioItem } from "../src/studio/src/model/studio-model.js";
import { signatureLine } from "../src/studio/src/design-model/contracts.js";
import * as vm from "../src/studio/src/inspector/design/view-model.js";
import { matchesEvaluatedContract, validContractDocuments } from "../src/studio/src/workspace/architecture-tree.js";
import { CORE, MODEL, SYSTEM, evaluationScope, item, modelSurfaceScope } from "./design_inspector_scope.js";

const names = (links: readonly vm.DependencyLink[]) => links.map(link => vm.itemName(link.item));
const link = (links: readonly vm.DependencyLink[], name: string) =>
  links.find(entry => vm.itemName(entry.item) === name);
const dependency = (source: StudioItem, target: StudioItem, through: string[]): DesignDependency => ({
  edge: {
    id: `${source.id}>${target.id}`, source: source.id, target: target.id, kind: "requires", resolution: "declared",
    scope_class: "internal", origin: "declared", drawn: true,
  },
  source, target, through, rationale: "r",
});
const operation = (id: string, over: Partial<DesignOperation> = {}): DesignOperation =>
  ({ id, name: id, visibility: null, parameters: [], returns: null, ...over });
const declared = (over: Partial<DesignInterface>): DesignInterface => ({
  id: "i", name: "I", origin: "declared", providerId: "component:eval", consumers: [], operations: [],
  dataTypes: [], proposal: false, ...over,
});

test("component lists only published records", () => {
  const model = vm.componentModel(MODEL(), item("component:model"));
  assert.equal(model.name, "model");
  assert.equal(model.componentId, "model");
  assert.equal(model.contractPath, "core/model/.archkeel.json");
  assert.deepEqual(model.operations.map(op => op.name), ["assemble", "owner_of"]);
  assert.deepEqual(model.responsibilities, ["Assign ownership and derive observed topology."]);
  assert.deepEqual(model.forbiddenResponsibilities, ["Decide grant or rule conformance."]);
  assert.deepEqual(new Set(names(model.providers)), new Set(["facts", "contract", "assembly"]));
  assert.deepEqual(link(model.providers, "contract")?.through, ["read"]);
  assert.deepEqual(link(model.providers, "assembly")?.through, ["assemble", "owner_of"]);
  assert.equal(link(model.providers, "contract")?.rationale, "Read validated intent.");
  assert.deepEqual(new Set(names(model.consumers)), new Set(["orchestration", "eval", "publisher"]));
  assert.deepEqual(link(model.consumers, "orchestration")?.through, ["assemble"]);
  assert.deepEqual(link(model.consumers, "eval")?.through, ["owner_of"]);
  assert.equal(model.providersOutsideView, 0);
  // Declared None is a published empty list; a missing list is not the same.
  assert.deepEqual(vm.componentModel(MODEL(), item("component:inventory")).forbiddenResponsibilities, []);
  const bare = vm.componentModel(MODEL(), { id: "component:x", name: "x", kind: "component" });
  assert.equal(bare.responsibilities, null);
  assert.equal(bare.forbiddenResponsibilities, null);
  assert.equal(bare.contractPath, null);
  assert.equal(bare.componentId, "component:x");
});

test("an empty through list is never expanded", () => {
  const model = vm.componentModel(MODEL(), item("component:model"));
  assert.deepEqual(link(model.providers, "facts")?.through, []);
});

test("unknown component is not listed", () => {
  const ghost: StudioItem = { id: "component:ghost", name: "ghost", kind: "component" };
  const base = MODEL();
  const odd = { ...base, dependencies: [
    ...base.dependencies,
    dependency(item("component:model"), ghost, ["x"]),
    dependency(ghost, item("component:model"), ["y"]),
  ] };
  const model = vm.componentModel(odd, item("component:model"));
  assert.ok(!names(model.providers).includes("ghost"));
  assert.ok(!names(model.consumers).includes("ghost"));
  assert.equal(model.providers.length, 3);
  assert.equal(model.consumers.length, 3);
  assert.equal(vm.findItem(odd, "component:ghost"), null);
});

test("a component shows operation names only", () => {
  const typed: StudioItem = {
    ...item("component:model"),
    parameters: [{ name: "p", annotation: "int" }], returns: "str", annotation: "Callable",
    signature_complete: true, class_kind: "protocol",
  };
  assert.deepEqual(vm.operationsOf(typed).map(op => Object.keys(op).sort()), [["identity", "name"], ["identity", "name"]]);
  assert.deepEqual(vm.operationsOf({ id: "c", name: "c", kind: "component", public: ["run"] }), [{ identity: "run", name: "run" }]);
  assert.deepEqual(vm.operationsOf({ id: "c", name: "c", kind: "component" }), []);
  const text = JSON.stringify(vm.componentModel(MODEL(), item("component:model")).operations);
  for (const word of ["parameters", "returns", "signature", "annotation"]) assert.ok(!text.includes(word), word);
});

test("a signature line uses published text only", () => {
  const evaluate = interfaceItems(evaluationScope().interfaces)[0].operations[0];
  assert.ok(evaluate);
  assert.equal(signatureLine(evaluate), "+ evaluate(model: &Model, hold: Option<&Reason>): Vec<Outcome>");
  assert.equal(signatureLine(operation("ping")), "+ ping()");
  assert.equal(signatureLine(operation("f", { returns: "T" })), "+ f(): T");
  assert.equal(signatureLine(operation("g", { parameters: [{ name: "a", type: "A" }, { name: "b", type: null }] })), "+ g(a: A, b)");
  assert.equal(signatureLine(operation("h", { parameters: [{ name: "a", type: null }] })), "+ h(a)");
});

test("the declared interface keeps its published signature, types and consumers", () => {
  const scoped = evaluationScope();
  const model = vm.interfaceModel(scoped, interfaceItems(scoped.interfaces)[0] ?? declared({}));
  assert.equal(model.name, "Evaluation");
  assert.deepEqual(model.badges, ["Planned"]);
  assert.equal(model.provider?.item?.id, "component:eval");
  assert.deepEqual(model.operations.map(entry => [entry.line, entry.signed]),
    [["+ evaluate(model: &Model, hold: Option<&Reason>): Vec<Outcome>", true]]);
  assert.deepEqual(model.dataTypes.map(row => [row.type.name, row.type.kind, row.referencedBy]), [
    ["Model", "class", ["evaluate"]], ["Reason", "class", ["evaluate"]], ["Outcome", "class", ["evaluate"]],
  ]);
  assert.equal(model.dataTypes[0].type.qualifiedName, "native.archkeel_model.model.Model");
  // A declared call comes first. The requires text names `evaluate`, which is no operation id.
  assert.deepEqual(model.consumers.map(row => [row.ref.name, row.basisLabel, row.used]), [
    ["orchestration", "declared call", ["evaluate"]],
    ["orchestration", "requires, through (text)", ["evaluate"]],
    ["publisher", "requires, through (text)", ["evaluate"]],
  ]);
  assert.deepEqual(names(model.requiredProviders), ["model"]);
  assert.equal(model.footnote, "Planned interface. Signature text as declared in the contract; not verified against the code.");
});

test("a missing list or reference stays missing", () => {
  const broken = declared({
    consumers: [
      { componentId: "component:orchestration", basis: "requires-through", operationIds: [] },
      { componentId: "component:nowhere", basis: "calls", operationIds: ["gone"] },
    ],
    operations: [operation("op")],
    dataTypes: [{ id: "t", name: "T", kind: "class", qualifiedName: "a.T", referencedBy: [] }],
  });
  const model = vm.interfaceModel(evaluationScope(), broken);
  assert.deepEqual(model.consumers.map(row => [row.ref.id, row.used]), [
    ["component:nowhere", ["gone"]], ["component:orchestration", []],
  ]);
  assert.equal(model.consumers[0].ref.item, null);
  assert.equal(model.consumers[0].ref.name, "component:nowhere");
  assert.deepEqual(model.dataTypes[0].referencedBy, []);
  assert.deepEqual(model.operations.map(entry => [entry.line, entry.signed]), [["+ op()", false]]);
  assert.equal(model.badges.length, 0);
  assert.equal(model.footnote, null);
  const orphan = vm.interfaceModel(evaluationScope(), declared({ providerId: null }));
  assert.equal(orphan.provider, null);
  assert.deepEqual(orphan.requiredProviders, []);
  const lost = vm.interfaceModel(evaluationScope(), declared({ providerId: "component:nowhere" }));
  assert.equal(lost.provider?.item, null);
  assert.deepEqual(lost.requiredProviders, []);
});

test("a component without a declared interface keeps its public surface with provenance and gets no interface", () => {
  const scoped = modelSurfaceScope();
  const model = vm.componentModel(scoped, item("component:model"));
  // The public names are the published ones, shown without a signature.
  assert.deepEqual(model.operations.map(entry => entry.name), ["assemble", "owner_of"]);
  // Provenance: the contract file that declares them.
  assert.equal(model.contractPath, scoped.contracts.get("component:model")?.path);
  assert.ok(model.contractPath !== null);
  // Nothing is invented: no provided interface, no interface in the set, no selectable interface.
  assert.deepEqual(model.providedInterfaces, []);
  assert.deepEqual(interfaceItems(scoped.interfaces), []);
  assert.equal(model.interfaceNotice, "No interface is declared.");
  assert.deepEqual(vm.resolveSelection(scoped, null, null, "derived-interface:component:model"),
    { kind: "missing", id: "derived-interface:component:model" });
  // The consumers keep the published `through` text of each requires entry.
  assert.deepEqual(new Set(model.consumers.map(link => vm.itemName(link.item))), new Set(["orchestration", "eval", "publisher"]));
  assert.ok(model.consumers.every(link => link.dependency.edge.kind === "requires"));
});

test("selection and heads", () => {
  const core = CORE();
  const resolve = vm.resolveSelection;
  assert.equal(resolve(core, null, null).kind, "scope");
  const owner = resolve(core, null, null);
  assert.equal(owner.kind === "scope" ? owner.model.item.id : null, "component:core");
  assert.equal(resolve(core, "component:model", null).kind, "component");
  assert.deepEqual(resolve(core, "component:nope", null), { kind: "missing", id: "component:nope" });
  assert.equal(resolve(core, "component:model", core.dependencies[0]).kind, "dependency");
  const evaluation = evaluationScope();
  // The provider component keeps its own selection. Only the interface id selects the interface.
  assert.equal(resolve(evaluation, "component:eval", null).kind, "component");
  assert.equal(resolve(evaluation, "component:eval", null, "evaluation").kind, "interface");
  assert.equal(resolve(evaluation, null, null, "evaluation").kind, "interface");
  assert.deepEqual(resolve(evaluation, null, null, "nope"), { kind: "missing", id: "nope" });
  assert.equal(resolve(evaluation, null, evaluation.dependencies[0], "evaluation").kind, "dependency");
  const bare: DesignScope = { ...evaluation, interfaces: { state: "not-loaded" } };
  assert.equal(resolve(bare, null, null, "evaluation").kind, "missing");
  const head = vm.panelHead;
  assert.deepEqual(head(resolve(core, "component:model", null)),
    { label: "UML COMPONENT", title: "model", note: "Target · read-only", badges: [] });
  assert.deepEqual(head(resolve(evaluation, null, null, "evaluation")), {
    label: "UML INTERFACE", title: "Evaluation", note: "Target · read-only", badges: ["Planned"],
  });
  assert.equal(head(resolve(core, "component:model", null), true).note, "Declared · read-only");
  const orch = core.dependencies.find(d => d.source.id === "component:orchestration" && d.target.id === "component:model");
  assert.ok(orch);
  assert.deepEqual(head({ kind: "dependency", dependency: orch }),
    { label: "UML RELATIONSHIP", title: "orchestration → model", note: "declared requires", badges: [] });
  assert.equal(head(resolve(core, null, null)).label, "Scope");
});

test("a component lists the interfaces it provides and requires", () => {
  const scoped = evaluationScope();
  const provider = vm.componentModel(scoped, item("component:eval"));
  assert.deepEqual(provider.providedInterfaces, [{ id: "evaluation", name: "Evaluation", operationCount: 1, used: [] }]);
  assert.deepEqual(provider.requiredInterfaces, []);
  const caller = vm.componentModel(scoped, item("component:orchestration"));
  assert.deepEqual(caller.requiredInterfaces, [{ id: "evaluation", name: "Evaluation", operationCount: 1, used: ["evaluate"] }]);
  assert.deepEqual(caller.providedInterfaces, []);
  assert.deepEqual(vm.componentModel(scoped, item("component:publisher")).requiredInterfaces[0].used, ["evaluate"]);
  const other = vm.componentModel(scoped, item("component:model"));
  assert.deepEqual([other.providedInterfaces, other.requiredInterfaces], [[], []]);
  const none = vm.componentModel(MODEL(), item("component:model"));
  assert.deepEqual([none.providedInterfaces, none.requiredInterfaces], [[], []]);
});

test("outside view dependencies are counted not hidden", () => {
  // The Core view publishes the dependencies of model only as aggregates, which carry no through.
  const inCore = vm.componentModel(CORE(), item("component:model"));
  assert.deepEqual(inCore.providers, []);
  assert.equal(inCore.providersOutsideView, 3);
  assert.deepEqual(new Set(names(inCore.consumers)), new Set(["orchestration", "eval", "publisher"]));
  const listed = vm.componentModel(CORE(), item("component:orchestration"));
  assert.equal(listed.providers.length, 5);
  assert.equal(listed.providersOutsideView, 0);
  const system = vm.componentModel(SYSTEM(), item("component:core"));
  assert.equal(system.providersOutsideView, 0);
  assert.deepEqual(new Set(names(system.consumers)), new Set(["shell", "report-explorer"]));
  assert.equal(vm.componentModel(MODEL(), item("component:assembly")).providersOutsideView, 0);
});

test("contract text is the published node", () => {
  const model = MODEL();
  const shown = vm.contractText(model, "component:model");
  assert.equal(shown?.path, "core/model/.archkeel.json");
  const published = model.contracts.get("component:model")?.node;
  assert.equal(shown?.text, JSON.stringify(published, null, 2));
  assert.deepEqual(JSON.parse(shown?.text ?? "null"), published);
  assert.equal(vm.contractText(model, "component:assembly"), null);
  assert.equal(vm.contractText(model, "component:nope"), null);
  assert.equal(vm.contractText(model, null)?.path, "core/model/.archkeel.json");
  const empty = { ...model, contracts: new Map([["component:model", { path: "p.json", node: null }]]) };
  assert.equal(vm.contractText(empty, "component:model"), null);
});

test("the Inspector says what each interface state means, and an empty list never reads as complete", () => {
  const owner = item("component:model");
  const withState = (interfaces: DesignScope["interfaces"]) => vm.componentModel({ ...MODEL(), interfaces }, owner);
  assert.equal(withState({ state: "complete", items: [] }).interfaceNotice, null);
  assert.equal(withState({ state: "not-loaded" }).interfaceState, "not-loaded");
  const notes = [
    withState({ state: "not-loaded" }),
    withState({ state: "unknown", reason: "r1" }),
    withState({ state: "empty" }),
    withState({ state: "partial", items: [], reason: "r2" }),
  ].map(model => model.interfaceNotice);
  assert.deepEqual(notes, [
    "Interfaces are not loaded yet.", "Interfaces not published: r1", "No interface is declared.", "Interfaces incomplete: r2",
  ]);
  assert.equal(new Set(notes).size, notes.length);
  assert.deepEqual(withState({ state: "partial", items: [], reason: "r2" }).providedInterfaces, []);
});

test("snapshot contract requires the complete evaluated revision", () => {
  const revision = "a".repeat(64);
  assert.equal(matchesEvaluatedContract(revision, revision, []), true);
  assert.equal(matchesEvaluatedContract(revision, "b".repeat(64), []), false);
  assert.equal(matchesEvaluatedContract(revision.slice(0, 8), revision, []), false);
  assert.equal(matchesEvaluatedContract(null, null, []), false);
  assert.equal(matchesEvaluatedContract(revision, revision, ["incomplete"]), false);
});


test("interface projection requires complete unique document identities", () => {
  const snapshot = (documents: Record<string, { id?: string }>) => ({ revision: "x", architectureRevision: "x", documents });
  assert.equal(validContractDocuments(snapshot({})), false);
  assert.equal(validContractDocuments(snapshot({ a: {} })), false);
  assert.equal(validContractDocuments(snapshot({ a: { id: "" } })), false);
  assert.equal(validContractDocuments(snapshot({ a: { id: "same" }, b: { id: "same" } })), false);
  assert.equal(validContractDocuments(snapshot({ a: { id: "a" }, b: { id: "b" } })), true);
});
