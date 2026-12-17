import assert from "node:assert/strict";
import { test } from "node:test";
import type { StudioEdge } from "../../src/studio/src/model/studio-model.js";
import type { StoryStep } from "../../src/studio/src/model/story-model.js";
import { stepEvidence, storyOrder } from "../../src/studio/src/story/transition-evidence.js";
import saved from "../../.archkeel/stories/query-studio-over-mcp.story.json";

const call: StudioEdge = {
  id: "r1", kind: "call", source: "a", target: "b", resolution: "resolved", expression: "b()",
  evidence: [{ path: "a.py", line: 3, role: "call" }],
};

const steps: StoryStep[] = [
  { node: "a", status: "recorded" },
  { node: "b", status: "resolved", calls: [call] },
  { node: "a", status: "unknown", transition: "return", reason: "The runtime return is not observed." },
  { node: "c", status: "unknown", reason: "Definition or call evidence is unavailable." },
  { node: "a", status: "claim", note: "On error, retry once.", reason: "The author claims this step." },
  { node: "d", status: "resolved", calls: [] },
];

test("a repeated name and a branch come from story order only", () => {
  const order = storyOrder(steps, 2);
  assert.deepEqual(order.occurrences, [0, 2, 4]);
  assert.deepEqual(order.next.map(item => [item.index, item.node, item.event]),
    [[1, "b", "call"], [3, "c", "call"], [5, "d", "call"]]);
  assert.equal(order.destinations, 3);
  assert.deepEqual(storyOrder(steps, 5), { occurrences: [5], next: [], destinations: 0 });
});

test("each step separates a checked call, a claim and missing evidence", () => {
  assert.deepEqual(stepEvidence(steps[1], 1), { checked: [call], claims: [], missing: null });
  const missing = stepEvidence(steps[3], 3);
  assert.deepEqual(missing.checked, []);
  assert.equal(missing.missing, "Definition or call evidence is unavailable.");
  const claim = stepEvidence(steps[4], 4);
  assert.deepEqual(claim.claims, ["On error, retry once."]);
  assert.match(claim.missing ?? "", /looks for no call/);
});

test("a resolved status without a located call site is missing evidence", () => {
  const unlocated: StudioEdge = { ...call, evidence: [{ path: "a.py", line: 0, role: "call" }] };
  for (const step of [steps[5], { ...steps[5], calls: [unlocated] }])
    assert.equal(stepEvidence(step, 5).checked.length, 0);
  assert.equal(stepEvidence(steps[5], 5).missing, "The story publishes no checked evidence for this step.");
});

test("a return keeps its checked forward call and its missing runtime return", () => {
  const back = stepEvidence({ ...steps[2], calls: [call] }, 2);
  assert.deepEqual(back.checked, [call]);
  assert.equal(back.missing, "The runtime return is not observed.");
});

test("two continuations to the same name stay two steps", () => {
  // In the saved story, main continues to query at step 2 (startup check) and step 6 (client dispatch).
  const order = storyOrder(saved.steps.map(({ node }) => ({ node, status: "unknown" })), 4);
  assert.deepEqual(order.occurrences, [0, 2, 4]);
  assert.deepEqual(order.next.map(item => item.index + 1), [2, 4, 6]);
  assert.equal(order.next[2].node, "archkeel.explorer.query.dispatch.query");
  assert.equal(order.destinations, 2);
});
