import assert from "node:assert/strict";
import { test } from "node:test";
import {
  placeEdgeLabel, shiftRoute, routeHitsCard, routesShareSegment,
} from "../../src/studio/src/uml/uml-geometry.js";

test("test_design_labels_keep_clear_of_cards_and_other_labels", () => {

  const route = [[{ x: 0, y: 40 }, { x: 200, y: 40 }, { x: 200, y: 80 }, { x: 240, y: 80 }]];
  const label = placeEdgeLabel("owner_of", route, []);
  assert.equal(label.x + label.width / 2, 100);
  assert.equal(label.y + label.height / 2, 40);
  const other = placeEdgeLabel("owner_of", route, [label]);
  assert.ok(other.x + other.width <= label.x || other.x >= label.x + label.width);
  const full = { x: 0, y: 0, width: 250, height: 100 };
  assert.equal(placeEdgeLabel("owner_of", route, [full]), undefined);
  assert.equal(placeEdgeLabel("", route, []), undefined);
  const vertical = placeEdgeLabel("read", [[{ x: 20, y: 20 }, { x: 20, y: 100 }]], []);
  assert.equal(vertical.x + vertical.width / 2, 20);
  assert.equal(vertical.y + vertical.height / 2, 60);
  const shifted = shiftRoute(route, { x: 10, y: 20 }, { x: 20, y: 30 });
  assert.deepEqual(shifted[0][0], { x: 10, y: 60 });
  assert.deepEqual(shifted[0].at(-1), { x: 260, y: 110 });
  assert.ok(shifted.every(section => section.every((point, index) =>
    index === 0 || point.x === section[index - 1].x || point.y === section[index - 1].y)));
  assert.equal(routeHitsCard(shifted, { x: 22, y: 57, width: 6, height: 6 }), true);
  assert.equal(routeHitsCard(shifted, { x: 0, y: 50, width: 10, height: 20 }), false);
  assert.equal(routesShareSegment(route, [[{ x: 210, y: 80 }, { x: 250, y: 80 }]]), true);
  assert.equal(routesShareSegment(route, [[{ x: 210, y: 81 }, { x: 250, y: 81 }]]), false);
  assert.equal(routesShareSegment(route, [[{ x: 240, y: 80 }, { x: 250, y: 80 }]]), false);
});
