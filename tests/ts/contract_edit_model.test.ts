import assert from "node:assert/strict";
import { test } from "node:test";
import { isEditAnswer } from "../../src/studio/src/api/studio-api-contract.js";
import {
  afterLostAnswer, dataTypeInput, describeEdit, offeredSelectors, setAliasBindings, mergeOperation, operationFields, parseNamedTypes, refusalOf, type EditAnswer,
} from "../../src/studio/src/model/contract-edit-model.js";

const answer = (fields: Partial<EditAnswer>): EditAnswer => ({
  outcome: "refused", cause: "stale", revision: "r2", files: [], message: "m", authorized: false,
  read_revision_before_retry: false, ...fields,
});

test("both editors offer whole nonempty interfaces and explicit operations, not individual type members", () => {
  assert.deepEqual(offeredSelectors({ id: "facts", provides: [
    { id: "identifiers", operations: [], uses: [{ type: "FactId", members: ["as_str"] }] },
    { id: "topology", operations: [{ name: "cycle_path" }] },
    { id: "empty", operations: [] },
  ] }), ["identifiers", "topology", "topology.cycle_path"]);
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
  assert.deepEqual(mergeOperation({ name: "get" }, { binding: "", parameters: "", returns: "", errors: "" }), { name: "get" });
  assert.deepEqual(mergeOperation({ name: "get" }, { binding: "m:get", parameters: "key: Text", returns: "Count", errors: "" }), {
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

test("a change of the binding keeps every other key, also the ones that the editor does not know", () => {
  const written = {
    name: "fetch", binding: "m:fetch", async: true, lifecycle: "planned", extra: { nested: [1, 2] },
    signature: { parameters: [{ name: "key", type: "text", omittable: true }, { name: "n", type: "integer" }], returns: "text" },
    errors: ["text"],
  };
  const form = operationFields(written);
  const merged = mergeOperation(written, { ...form, binding: "m:fetch_all" });
  assert.deepEqual(merged, { ...written, binding: "m:fetch_all" });
  // The order of the keys is the written order: the file differs in one line.
  assert.deepEqual(Object.keys(merged), Object.keys(written));
});

test("an edit of a parameter type keeps its flag, and no key of the record can be dropped by the form", () => {
  const written = {
    name: "f", async: true,
    signature: { parameters: [{ name: "key", type: "text", omittable: true }], returns: "text" },
  };
  const form = operationFields(written);
  const merged = mergeOperation(written, { ...form, parameters: "key: integer", errors: "" });
  assert.deepEqual(merged.signature, { parameters: [{ name: "key", type: "integer", omittable: true }], returns: "text" });
  assert.equal(merged.async, true);
  // A part that is not a plain name is read-only and stays as written, whatever the form holds.
  const complex = { name: "g", signature: { parameters: [], returns: { optional: "text" } }, errors: [{ list: "text" }] };
  const fields = operationFields(complex);
  assert.deepEqual(fields.editable, { parameters: true, returns: false, errors: false });
  const kept = mergeOperation(complex, { binding: "", parameters: "", returns: "integer", errors: "text" });
  assert.deepEqual(kept.signature, complex.signature);
  assert.deepEqual(kept.errors, complex.errors);
  // A non-editable parameter list stays as written while an editable return type can change.
  const complexParams = { name: "h", signature: { parameters: [{ name: "x", type: { list: "text" } }], returns: "text" } };
  assert.deepEqual(operationFields(complexParams).editable, { parameters: false, returns: true, errors: true });
  const mergedParams = mergeOperation(complexParams, { binding: "", parameters: "x: integer", returns: "integer", errors: "" });
  assert.deepEqual(mergedParams.signature, { parameters: [{ name: "x", type: { list: "text" } }], returns: "integer" });
});

test("the editor stages exact identities and edits only explicit alias uses", () => {
  const alias = dataTypeInput("alias", " Element ", " pkg.xml:Element ");
  const external = dataTypeInput("external", " Random ", " random:Random ");
  assert.deepEqual(alias, { kind: "alias", name: "Element", binding: "pkg.xml:Element" });
  assert.deepEqual(external, { kind: "external", name: "Random", reference: "random:Random" });
  assert.match(describeEdit({ op: "add_type", component: "app", data_type: external }), /random:Random/);
  const previous = { component: "api", rationale: "Use XML.", through: [], constants: ["VERSION"], types: ["Token"] };
  const use = { type: "Document", members: ["read"] };
  const changed = setAliasBindings({ ...previous, uses: [use] }, ["Element", "Other"], ["Element"]);
  assert.deepEqual(changed.uses, [use, { type: "Element", members: [] }]);
  assert.deepEqual(setAliasBindings(changed, ["Element"], []), { ...previous, uses: [use] });
  assert.deepEqual(setAliasBindings({ ...previous, uses: [{ type: "Element", members: [] }] }, ["Element"], []), previous);
  const summary = describeEdit({ op: "set_grant", component: "app", grant: changed });
  assert.match(summary, /transport only \(no field rights\): Token/);
  assert.match(summary, /explicit uses: Document \(read\), Element/);
});
