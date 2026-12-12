import assert from "node:assert/strict";
import { test } from "node:test";
import type { DeclaredUml } from "../../src/studio/src/model/studio-model.js";
import { declaredDrawing } from "../../src/studio/src/uml/declared-drawing.js";
import { layoutGraph } from "../../src/studio/src/uml/layout-engine.js";
import { readLayout } from "../../src/studio/src/uml/placement.js";

// Studio places every drawing with its own typed engine module (the pinned ELK).

const uml: DeclaredUml = {
  entities: [
    { id: "gateway", kind: "interface", qualified_name: "shop.Gateway" },
    { id: "thing", kind: "class", qualified_name: "shop.Thing" },
  ],
  relationships: [{ id: "realization", kind: "realizes", source_id: "thing", target_id: "gateway" }],
};

test("the layout engine of Studio is a function", () => {
  assert.equal(typeof layoutGraph, "function");
});

test("a drawing that Studio builds is placed and routed in the shape that Studio reads", async () => {
  const { drawing } = declaredDrawing(uml, "interfaces");
  const placed = readLayout(await layoutGraph(drawing.graph));
  for (const id of drawing.cards.keys()) {
    const node = placed.nodes.find(candidate => candidate.id === id);
    assert.ok(node !== undefined, id);
    assert.ok(Number.isFinite(node.position.x) && Number.isFinite(node.position.y) && node.width > 0, id);
  }
  for (const line of drawing.lines) assert.ok((placed.routes.get(line.id) ?? []).length > 0, line.id);
});

test("a graph with a relation to a missing node is refused, not drawn", async () => {
  const broken: ElkNode = {
    id: "root", children: [{ id: "a", width: 10, height: 10 }],
    edges: [{ id: "e", sources: ["a"], targets: ["missing"] }],
  };
  await assert.rejects(layoutGraph(broken));
});

// Replaces the page test "the Explorer arranges when the page never gets an animation frame": a throttled tab or a
// headless run still arranges, because the timer of the engine ends the wait for the frame.
test("the layout arranges when the page never gives an animation frame", async () => {
  const holder = globalThis as unknown as Record<string, unknown>;
  holder.requestAnimationFrame = () => 0;
  holder.document = { hidden: false };
  try {
    const { drawing } = declaredDrawing(uml, "interfaces");
    const placed = readLayout(await layoutGraph(drawing.graph));
    for (const id of drawing.cards.keys()) assert.ok(placed.nodes.some(node => node.id === id), id);
  } finally {
    delete holder.requestAnimationFrame;
    delete holder.document;
  }
});
