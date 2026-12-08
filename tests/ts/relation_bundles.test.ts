import assert from "node:assert/strict";
import { test } from "node:test";
import type { MapEdge, StudioItem } from "../../studio/src/model/studio-model.js";
import { bundleId, bundleRelations } from "../../studio/src/whiteboard/relations.js";

const item = (id: string): StudioItem => ({ id, name: id, kind: "component" });
const edge = (id: string, kind: MapEdge["kind"]): MapEdge => ({
  id, source: "component:a", target: "component:b", kind, resolution: "resolved", scope_class: "internal",
  origin: "observed", drawn: true,
});

// Not claimed: the ids of the retired page scene. The ids of the Studio diagram stay distinct for parallel
// relations between two components (the guarantee that `report-scene.js` stated for its own edges).
test("parallel relations of two interfaces and a call between two components keep distinct ids", () => {
  const entries = new Map([item("component:a"), item("component:b")].map(entry => [entry.id, entry]));
  const page = { parent: "system", items: [...entries.values()], groups: [], stubs: [] };
  const edges = [edge("i1", "interface"), edge("i2", "interface"), edge("c1", "call")];
  const { lines } = bundleRelations(entries, page, edges, new Set());
  const ids = lines.map(bundleId);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(lines.length, 2);
  const interfaces = lines.find(line => line.kind === "interface");
  assert.deepEqual(interfaces?.relations.map(relation => relation.id), ["i1", "i2"]);
  assert.equal(lines.find(line => line.kind === "call")?.relations.length, 1);
});
