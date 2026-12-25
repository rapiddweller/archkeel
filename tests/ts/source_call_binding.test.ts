import assert from "node:assert/strict";
import { test } from "node:test";
import { isEdge } from "../../src/studio/src/api/studio-api-records.js";

// One row for each kind of the FACTS record `NavigationBinding`, with each field that the kind requires.
const bindings: Record<string, string>[] = [
  { kind: "module" },
  { kind: "import", import_id: "IMP-a" },
  { kind: "star_export", import_id: "IMP-a", export_id: "IMP-b" },
  { kind: "constructed", constructor_id: "CAL-a", class_id: "CLS-c" },
  { kind: "receiver", class_id: "CLS-c" },
  { kind: "written_name", evidence: "EVD-w" },
  { kind: "analyzer", producer: "ty 0.0.1" },
];
const edge = { kind: "source_call", id: "site", source: "app.handler", target: "app.model", resolution: "candidate" };

for (const binding of bindings) {
  test(`a source call keeps the ${binding.kind} binding witness`, () => {
    assert.ok(isEdge({ ...edge, binding, trust: "linked" }));
    assert.ok(!isEdge({ ...edge, kind: "import", binding }));
    assert.ok(!isEdge({ ...edge, binding: { ...binding, invented: "x" } }));
  });
  for (const field of Object.keys(binding).filter(key => key !== "kind")) {
    test(`a source call without ${field} of the ${binding.kind} binding is refused`, () => {
      const { [field]: _removed, ...rest } = binding;
      assert.ok(!isEdge({ ...edge, binding: rest }));
      assert.ok(!isEdge({ ...edge, binding: { ...binding, [field]: null } }));
    });
  }
}

test("a source call with an unknown binding kind is refused", () => {
  for (const binding of [{ kind: "dynamic" }, { kind: "compiler_signature" }, {}, null]) {
    assert.ok(!isEdge({ ...edge, binding }));
  }
});
