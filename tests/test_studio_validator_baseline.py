# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The baseline of the generated validators: real replies pass and every schema guarantee holds.

A replacement of the validation library must pass this table unchanged.
"""

import copy
import json
import subprocess
from pathlib import Path

import pytest
from studio_dataset import marker_6_documents, publish_target_tree

from archkeel.explorer.query.dispatch import query

ROOT = Path(__file__).resolve().parents[1]
pytestmark = pytest.mark.usefixtures("studio_assets")

EDGE = {
    "id": "e",
    "source": "a",
    "target": "b",
    "kind": "requires",
    "resolution": "declared",
    "scope_class": "internal",
    "origin": "declared",
    "drawn": True,
}

SCRIPT = """
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { standaloneEsm } from "%(studio)s/standalone-esm.mjs";
import map from "%(built)s/map.mjs";
import * as contract from "%(built)s/contract.mjs";
import directMap from "%(studio)s/src/api/map-page-validate.ts";
import * as directContract from "%(studio)s/src/design-interface/contract-validate.ts";

assert.throws(
  () => standaloneEsm("const helper = require(target).default;"),
  /literal specifier/,
);

const require = createRequire(new URL("%(studio)s/package.json"));
const Ajv = require("ajv");
const Ajv2020 = require("ajv/dist/2020");
const schema = name => JSON.parse(readFileSync(new URL(name, "%(schemas)s/"), "utf8"));
const mapSchema = schema("studio-map-page.schema.json");
const contractSchema = schema("archkeel-contract-6.schema.json");
const reference = new Ajv2020({ strict: false }).addSchema(contractSchema, "contract6");
const pack = (map, contract) => ({
  map, interface: contract.validateInterface,
  data_type: contract.validateDataType, grant: contract.validateGrant,
});
const expected = {
  map: new Ajv().compile(mapSchema),
  interface: reference.getSchema("contract6#/$defs/Interface"),
  data_type: reference.getSchema("contract6#/$defs/DataType"),
  grant: reference.getSchema("contract6#/$defs/Grant"),
};
const bundled = pack(map, contract);
const direct = pack(directMap, directContract);
const cases = JSON.parse(readFileSync(process.argv[2], "utf8"));
const results = new Map();
// Run in both orders to cover success after failure and failure after success.
for (const [name, kind, value] of [...cases, ...cases.toReversed()]) {
  const valid = expected[kind](value);
  for (const [label, validator] of [["bundle", bundled[kind]], ["Node ESM", direct[kind]]]) {
    assert.equal(validator(value), valid, `${label}: ${name}`);
    assert.deepEqual(validator.errors, expected[kind].errors, `${label}: ${name}`);
  }
  results.set(name, valid);
}
console.log(JSON.stringify([...results]));
"""


def bundle_validators(out: Path) -> None:
    """Bundle the two tracked generated modules: their ajv helpers are installed packages."""
    esbuild = ROOT / "src/studio/node_modules/.bin/esbuild"
    if not esbuild.is_file():
        pytest.skip("the Studio packages are not installed")
    for name, source in (
        ("map", "src/studio/src/api/map-page-validate.ts"),
        ("contract", "src/studio/src/design-interface/contract-validate.ts"),
    ):
        subprocess.run(
            [
                str(esbuild),
                str(ROOT / source),
                "--bundle",
                "--format=esm",
                f"--outfile={out}/{name}.mjs",
            ],
            check=True,
            capture_output=True,
        )


def _run(tmp_path: Path, cases: list[tuple[str, str, object]]) -> dict[str, bool]:
    bundle_validators(tmp_path)
    (tmp_path / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
    script = tmp_path / "run.mjs"
    inputs = {
        "built": tmp_path.as_uri(),
        "studio": (ROOT / "src/studio").as_uri(),
        "schemas": (ROOT / "schema").as_uri(),
    }
    script.write_text(SCRIPT % inputs, encoding="utf-8")
    result = subprocess.run(
        ["node", str(script), str(tmp_path / "cases.json")],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr[-2500:]
    return {name: ok for name, ok in json.loads(result.stdout)}


def _mutate(base: dict, path: list, value: object = ...) -> dict:
    """A copy of `base` with the key at `path` set to `value`, or removed when `value` is `...`."""
    out = copy.deepcopy(base)
    node = out
    for step in path[:-1]:
        node = node[step]
    if value is ...:
        del node[path[-1]]
    else:
        node[path[-1]] = value
    return out


def baseline_cases(
    tmp_path: Path, core_binary: Path
) -> tuple[list[tuple[str, str, object]], set[str]]:
    """The table of the baseline: (name, validator, document) and the names that must be valid."""
    documents = marker_6_documents()
    snapshot = publish_target_tree(tmp_path / "v6", documents, core_binary)
    reply = query(snapshot, tmp_path / "v6", "map", {})
    assert reply["items"], "the real reply holds items"
    with_edge = {**reply, "edges": [EDGE], "edge_total": 1}
    api = documents["api/.archkeel.json"]
    interface = api["provides"][0]
    record = next(entry for entry in api["types"] if entry["kind"] == "record")
    enumeration = next(entry for entry in api["types"] if entry["kind"] == "enumeration")
    grant = documents[".archkeel.json"]["requires"][0]
    cases = [
        # Real data passes.
        ("real map reply", "map", reply),
        ("real map reply with a valid edge", "map", with_edge),
        ("real interface", "interface", interface),
        (
            "map of sets",
            "interface",
            _mutate(
                interface,
                ["operations", 0, "signature", "returns"],
                {"map": ["text", {"set": "text"}]},
            ),
        ),
        (
            "set with two element types",
            "interface",
            _mutate(
                interface, ["operations", 0, "signature", "returns"], {"set": ["text", "bool"]}
            ),
        ),
        ("real record", "data_type", record),
        ("real enumeration", "data_type", enumeration),
        ("real grant", "grant", grant),
        # required
        ("map: required snapshot missing", "map", _mutate(reply, ["snapshot"])),
        ("map: required edges missing", "map", _mutate(reply, ["edges"])),
        ("interface: required id missing", "interface", _mutate(interface, ["id"])),
        ("grant: required through missing", "grant", _mutate(grant, ["through"])),
        # additionalProperties
        ("map: extra top-level key", "map", _mutate(reply, ["invented"], 1)),
        ("map: extra key in an item", "map", _mutate(reply, ["items", 0, "invented"], 1)),
        (
            "map: extra key in scope_counts",
            "map",
            _mutate(reply, ["scope_counts", "internal", "invented"], 1),
        ),
        ("interface: extra key", "interface", _mutate(interface, ["invented"], 1)),
        (
            "interface: extra key in an operation",
            "interface",
            _mutate(interface, ["operations", 0, "invented"], 1),
        ),
        # enum
        (
            "map edge: origin outside the enum",
            "map",
            _mutate(with_edge, ["edges", 0, "origin"], "guessed"),
        ),
        (
            "map edge: scope_class outside the enum",
            "map",
            _mutate(with_edge, ["edges", 0, "scope_class"], "far"),
        ),
        (
            "interface: lifecycle outside the enum",
            "interface",
            _mutate(interface, ["operations", 0, "lifecycle"], "built"),
        ),
        ("grant: obligation outside the enum", "grant", _mutate(grant, ["obligation"], "maybe")),
        # pattern (the map schema declares none; the contract schema does)
        (
            "interface: id breaks the slug pattern",
            "interface",
            _mutate(interface, ["id"], "Bad Id"),
        ),
        (
            "interface: binding breaks its pattern",
            "interface",
            _mutate(interface, ["operations", 0, "binding"], "no-colon"),
        ),
        # bounds and uniqueness
        ("map: empty snapshot (minLength)", "map", _mutate(reply, ["snapshot"], "")),
        ("map: negative count (minimum)", "map", _mutate(reply, ["group_total"], -1)),
        ("interface: no operation (minItems)", "interface", _mutate(interface, ["operations"], [])),
        (
            "grant: the same reference twice (uniqueItems)",
            "grant",
            _mutate(grant, ["through"], ["calls.fetch", "calls.fetch"]),
        ),
        # oneOf and anyOf
        ("map: coverage as a number (oneOf)", "map", _mutate(reply, ["coverage"], 5)),
        ("map: coverage null (oneOf branch)", "map", _mutate(reply, ["coverage"], None)),
        (
            "type expression with two keys (anyOf)",
            "interface",
            _mutate(
                interface, ["operations", 0, "signature", "returns"], {"list": "a", "optional": "b"}
            ),
        ),
        ("data type: record with no fields (oneOf)", "data_type", _mutate(record, ["fields"])),
        (
            "data type: enumeration with fields (oneOf)",
            "data_type",
            {**enumeration, "fields": record["fields"]},
        ),
        ("data type: unknown kind (oneOf)", "data_type", _mutate(record, ["kind"], "union")),
    ]
    expected_valid = {
        "real map reply",
        "real map reply with a valid edge",
        "real interface",
        "map of sets",
        "real record",
        "real enumeration",
        "real grant",
        "map: coverage null (oneOf branch)",
    }
    return cases, expected_valid


def test_the_generated_validators_keep_every_guarantee(tmp_path: Path, core_binary: Path) -> None:
    cases, expected_valid = baseline_cases(tmp_path, core_binary)
    outcome = _run(tmp_path, cases)
    wrong = {name: ok for name, ok in outcome.items() if ok != (name in expected_valid)}
    assert not wrong, f"guarantees that do not hold: {wrong}"
    assert len(outcome) == len(cases)
