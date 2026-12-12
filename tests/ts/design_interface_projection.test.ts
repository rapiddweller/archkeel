import assert from "node:assert/strict";
import { test } from "node:test";
import published from "../design_interface_published.json";
import type { ContractNodeView } from "../../src/studio/src/design-model/contracts.js";
import type { StudioEdge, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  contractExport,
  interfacesForScope,
  scopeFromPublished,
} from "../../src/studio/src/design-interface/design-scope.js";

// The fixture is the real reply of `studio --target` on fixtures/archkeel-target: the `map` reply of the
// `core` scope and the `relations` replies of `eval` and `model`.

function openTargetOf(value: string): "map" | "source" {
  switch (value) {
    case "map": case "source": return value;
    default: throw new Error("unexpected open target " + value);
  }
}

const items: readonly StudioItem[] = published.map.items.map(raw => ({ ...raw, open_target: openTargetOf(raw.open_target) }));
const itemsById = new Map(items.map(entry => [entry.id, entry]));

function item(name: string): StudioItem {
  const found = items.find(candidate => candidate.name === name);
  if (found === undefined) throw new Error("no published component " + name);
  return found;
}

function publishedRequires(): StudioEdge[] {
  return published.map.edges
    .filter(edge => edge.kind === "requires" && edge.aggregate !== true)
    .map(edge => ({
      id: edge.id,
      source: edge.source,
      target: edge.target,
      kind: edge.kind,
      resolution: edge.resolution,
      through: edge.through,
      rationale: edge.rationale,
    }));
}

test("scopeFromPublished builds internal and boundary dependencies and counts unknown endpoints", () => {
  const owner = item("eval");
  const members = [item("model"), item("store")];
  const ghost: StudioEdge = {
    id: "ghost:edge",
    source: owner.id,
    target: "component:does-not-exist",
    kind: "requires",
    resolution: "declared",
  };
  const baseline = scopeFromPublished("components", owner, members, itemsById, publishedRequires(), new Map());
  const result = scopeFromPublished("components", owner, members, itemsById, [...publishedRequires(), ghost], new Map());
  assert.equal(result.dropped, baseline.dropped + 1);
  assert.ok(result.scope.dependencies.length > 0);
  assert.ok(result.scope.dependencies.every(dep => dep.edge.origin === "declared" && dep.edge.drawn));
});

test("interfacesForScope projects v6 contract documents and isolates Interface view to its provider", () => {
  const owner = item("eval");
  const consumer = item("model");
  const contracts = new Map<string, ContractNodeView>([
    [owner.id, {
      path: "eval/.archkeel.json",
      node: {
        id: "eval",
        provides: [{
          id: "evaluation",
          operations: [{ name: "evaluate", binding: "archkeel_eval:evaluate" }],
        }],
      },
    }],
    [consumer.id, {
      path: "model/.archkeel.json",
      node: {
        id: "model",
        provides: [{
          id: "modeling",
          operations: [{ name: "build", binding: "archkeel_model:build" }],
        }],
        requires: [{ component: "eval", rationale: "Run eval.", through: ["evaluation.evaluate"] }],
      },
    }],
  ]);
  const full = scopeFromPublished("components", owner, [consumer], itemsById, [], contracts).scope;
  const fullSet = interfacesForScope(full);
  assert.equal(fullSet.state, "complete");
  assert.deepEqual(fullSet.items.map(entry => entry.id).sort(), ["component:eval:evaluation", "component:model:modeling"]);

  const providerOnly = scopeFromPublished("interface", owner, [owner], itemsById, [], contracts).scope;
  const providerSet = interfacesForScope(providerOnly);
  assert.equal(providerSet.state, "complete");
  assert.deepEqual(providerSet.items.map(entry => entry.id), ["component:eval:evaluation"]);
});

test("contractExport returns sorted JSON when every component publishes its node, else null", () => {
  const evalItem = item("eval");
  const modelItem = item("model");
  const complete = new Map<string, ContractNodeView>([
    [modelItem.id, { path: "model/.archkeel.json", node: { id: "model" } }],
    [evalItem.id, { path: "eval/.archkeel.json", node: { id: "eval" } }],
  ]);
  const exported = contractExport(complete, [modelItem, evalItem]);
  assert.ok(exported !== null);
  assert.deepEqual(Object.keys(JSON.parse(exported)), ["eval/.archkeel.json", "model/.archkeel.json"]);

  const incomplete = new Map<string, ContractNodeView>([
    [evalItem.id, { path: "eval/.archkeel.json", node: null }],
  ]);
  assert.equal(contractExport(incomplete, [evalItem]), null);
});

test("the published relations replies state the same through lists as the map", () => {
  const throughOf = new Map(published.map.edges.filter(edge => edge.aggregate !== true).map(edge => [edge.id, edge.through]));
  let compared = 0;
  for (const reply of Object.values(published.relations)) {
    for (const relation of reply.items) {
      if (!throughOf.has(relation.id)) continue;
      assert.deepEqual(relation.through, throughOf.get(relation.id));
      compared += 1;
    }
  }
  assert.ok(compared >= 5);
});
