# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check how the Inspector presents published definitions."""

import subprocess
from pathlib import Path


def test_observed_surface_presentation() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import {
  enumMembers, moduleState, publishedDefinition, signatureParts, signatureText, surfaceRows,
  typeParts, visibilityLabel,
} from "./src/archkeel/cli/assets/inspector/ObservedSurfaceModel.js";

const row = (name, kind, extra) => ({ id: name, name, kind, ...extra });
const written = { kind: "public", basis: "declared", spelling: "pub" };
const fn = row("run", "function", {
  visibility_detail: written,
  parameters: [{ name: "input", annotation: "&Input" }, { name: "self" }],
  returns: "Result<Output, Error>",
});
const en = row("Result", "class", {
  class_kind: "enum", visibility_detail: written, enum_members: ["Ok", "Err"],
});
const pkg = row("Local", "class", {
  class_kind: "class",
  visibility_detail: { kind: "package", basis: "declared", spelling: "pub(crate)" },
});
const hidden = row("_hidden", "function", {
  visibility_detail: { kind: "private", basis: "convention", spelling: "_hidden" },
});
const unmarked = row("other", "constant");
const rows = [fn, en, pkg, hidden, unmarked];

const found = surfaceRows(rows, "", false, 0);
assert.equal(found.loaded, 3);
assert.equal(found.matches, 3);
assert.deepEqual(found.groups.map(group => [group.label, group.total, group.items]), [
  ["Functions", 1, [fn]], ["Enums", 1, [en]], ["Visibility not published", 1, [unmarked]],
]);
assert.deepEqual(surfaceRows(rows, "LOCAL", true, 0).groups[0].items, [pkg]);
assert.equal(surfaceRows(rows, "LOCAL", false, 0).matches, 0);
assert.equal(surfaceRows(rows, "_hidden", true, 0).matches, 0);
assert.equal(surfaceRows(rows, "error", false, 0).matches, 1);
const many = Array.from({ length: 60 }, (_, i) =>
  row(`f${i}`, "function", { visibility_detail: written }));
assert.equal(surfaceRows(many, "", false, 0).groups[0].items.length, 50);
assert.equal(surfaceRows(many, "", false, 1).groups[0].items.length, 10);
assert.equal(surfaceRows(many, "", false, 1).groups[0].total, 60);
assert.equal(visibilityLabel(fn.visibility_detail), "written pub");
assert.equal(visibilityLabel(pkg.visibility_detail), "written pub(crate)");
assert.equal(visibilityLabel(hidden.visibility_detail), "naming convention: _hidden");
assert.equal(visibilityLabel(undefined), "Visibility not published");
assert.deepEqual(enumMembers(en), ["Ok", "Err"]);
assert.deepEqual(enumMembers({ ...en, enum_members: undefined }), []);
assert.deepEqual(enumMembers({ ...fn, enum_members: ["Never shown"] }), []);
assert.equal(signatureText(fn), "run(input: &Input, self) -> Result<Output, Error>");
assert.equal(signatureText({ ...fn, returns: undefined }), "run(input: &Input, self)");
assert.equal(signatureText({ ...fn, parameters: undefined }), "run(…) -> Result<Output, Error>");
assert.equal(signatureText(en), "Result");
assert.deepEqual(signatureParts(fn).filter(part => part.kind === "type").map(part => part.text),
  ["&Input", "Result<Output, Error>"]);

const published = row("definition-1", "class", { name: "example.Input" });
const defined = {
  shape: "named", text: "Input", binding: { binding: "defined", target: published.id },
};
const union = { shape: "union", text: "Input | None", arms: [defined, { shape: "nothing" }] };
const known = new Map([[published.id, published]]);
assert.deepEqual(typeParts("Input | None", union), [
  { kind: "type", text: "Input", target: published.id },
  { kind: "syntax", text: " | " },
  { kind: "type", text: "None" },
]);
assert.equal(publishedDefinition(typeParts("Input", defined)[0], known), published);
assert.equal(publishedDefinition(typeParts("Input", { ...defined, binding: {
  binding: "defined", target: published.name,
} })[0], known), undefined);
assert.equal(publishedDefinition(typeParts("Input", defined)[0], new Map()), undefined);
const parameterWithShape = {
  ...fn, parameters: [{ name: "input", annotation: "Input", shape: defined }],
};
assert.deepEqual(signatureParts(parameterWithShape).find(part => part.kind === "type"),
  { kind: "type", text: "Input", target: published.id });
const invalidShape = { ...defined, binding: { binding: "other", target: published.id } };
assert.deepEqual(typeParts("As written", invalidShape), [{ kind: "type", text: "As written" }]);
assert.deepEqual(typeParts("str | None", { shape: "union", text: "str | None", arms: [
  { shape: "primitive", text: "str", name: "str" }, { shape: "nothing" },
] }).map(part => part.text), ["str", " | ", "None"]);
assert.equal(typeParts("Optional[Input]", union).map(part => part.text).join(""),
  "Optional[Input] (arms: Input | None)");

const page = { items: [], next_cursor: null, coverage: { complete: true, truncated: false } };
assert.equal(moduleState({ status: "notLoaded" }).label, "Not loaded");
assert.equal(moduleState({ status: "loading" }).label, "Loading…");
assert.equal(moduleState({ status: "failed" }).label, "Unknown");
assert.equal(moduleState({ status: "loaded", page }).label, "None (confirmed)");
assert.equal(moduleState({ status: "loaded", page: { ...page, items: [fn] } }).label, "Available");
const incomplete = [{ items: [unmarked] }, { coverage: undefined }, { next_cursor: "another" }];
for (const missing of incomplete) {
  assert.equal(moduleState({ status: "loaded", page: { ...page, ...missing } }).label, "Unknown");
}
"""
    subprocess.run(["node", "--input-type=module", "-e", script], cwd=root, check=True)
