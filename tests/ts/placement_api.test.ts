import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import type { ElkNode } from "elkjs";
import type { DeclaredUml } from "../../studio/src/studio-model.js";
import { declaredDrawing } from "../../studio/src/uml/declared-drawing.js";
import { readLayout } from "../../studio/src/uml/placement.js";

// The page loads the pinned ELK engine and `report-placement.js` as scripts. Studio reads one function of them:
// `window.ArchkeelReportPlacement.layout(graph)`. The test loads both files the same way and calls it.
// ELK does not run inside a `vm` context, so the engine is required as a module and the script runs in the global scope.
const assets = "native/report/assets/explorer/";
type Library = { layout(graph: ElkNode): Promise<ElkNode> };
function loadPlacement(): Library {
  const holder = globalThis as unknown as { ELK?: unknown; window?: unknown; ArchkeelReportPlacement?: Library };
  holder.ELK = createRequire(process.cwd() + "/")("./" + assets + "elkjs-0.12.0.bundled.js");
  holder.window = globalThis;
  (0, eval)(readFileSync(assets + "report-placement.js", "utf8"));
  const library = holder.ArchkeelReportPlacement;
  if (library === undefined) throw new Error("The placement script did not publish ArchkeelReportPlacement.");
  return library;
}

const uml: DeclaredUml = {
  schema_version: "test",
  entities: [
    { id: "gateway", kind: "interface", qualified_name: "shop.Gateway" },
    { id: "thing", kind: "class", qualified_name: "shop.Thing" },
  ],
  relationships: [{ id: "realization", kind: "realizes", source_id: "thing", target_id: "gateway" }],
};

test("the placement library offers the layout function that Studio reads", () => {
  assert.equal(typeof loadPlacement().layout, "function");
});

test("a drawing that Studio builds is placed and routed in the shape that Studio reads", async () => {
  const { drawing } = declaredDrawing(uml, "interfaces");
  const placed = readLayout(await loadPlacement().layout(drawing.graph));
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
  await assert.rejects(loadPlacement().layout(broken));
});
