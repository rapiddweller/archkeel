import assert from "node:assert/strict";
import { test } from "node:test";
import { isEditAnswer } from "../../studio/src/api/studio-api-contract.js";
import {
  afterLostAnswer, describeEdit, operationInput, parseNamedTypes, refusalOf, type EditAnswer,
} from "../../studio/src/model/contract-edit-model.js";

const answer = (fields: Partial<EditAnswer>): EditAnswer => ({
  outcome: "refused", cause: "stale", revision: "r2", files: [], message: "m", authorized: false,
  read_revision_before_retry: false, ...fields,
});

test("a stale refusal is a conflict that names the current revision and keeps the draft", () => {
  const refusal = refusalOf(answer({}));
  assert.equal(refusal?.kind, "conflict");
  assert.equal(refusal?.revision, "r2");
});

test("an invalid refusal carries the reason of the Writer, and an applied answer is no refusal", () => {
  assert.match(refusalOf(answer({ cause: "invalid", message: "SM14 in b" }))?.text ?? "", /SM14 in b/);
  assert.equal(refusalOf(answer({ outcome: "applied", cause: null })), null);
  assert.equal(refusalOf(answer({ outcome: "unknown_outcome", cause: null }))?.kind, "lost");
});

test("an answer that says authorized, or an unknown word, is not read", () => {
  assert.equal(isEditAnswer(answer({})), true);
  assert.equal(isEditAnswer({ ...answer({}), authorized: true }), false);
  assert.equal(isEditAnswer({ ...answer({}), outcome: "allowed" }), false);
});

test("a half signature is never built: both keys or none", () => {
  assert.deepEqual(operationInput("get", "", "", ""), { name: "get" });
  assert.deepEqual(operationInput("get", "m:get", "key: Text", "Count"), {
    name: "get", binding: "m:get", signature: { parameters: [{ name: "key", type: "Text" }], returns: "Count" },
  });
  assert.deepEqual(parseNamedTypes("a: T\n\n b : U "), [{ name: "a", type: "T" }, { name: "b", type: "U" }]);
});

test("a pending edit reads as one line", () => {
  assert.equal(describeEdit({ op: "add_grant", component: "b", grant: { component: "a", rationale: "r", through: ["p.x"] } }),
    "b: require a through p.x");
});

test("a failure before the write says Not saved; a lost answer claims nothing until the disk is read", () => {
  assert.match(refusalOf(answer({ outcome: "could_not_run", cause: null }))?.text ?? "", /^Not saved/);
  assert.equal(refusalOf(answer({ outcome: "failed_after_write", cause: "store" }))?.kind, "lost");
  assert.equal(afterLostAnswer("rev-a", "rev-a").kind, "failed");
  assert.match(afterLostAnswer("rev-a", "rev-a").text, /^Not saved.*unchanged/);
  assert.equal(afterLostAnswer("rev-a", "rev-b").kind, "lost");
  assert.match(afterLostAnswer("rev-a", "rev-b").text, /^Unknown whether/);
  assert.equal(afterLostAnswer("rev-a", null).kind, "lost");
});
