# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The tracked validators are standard ajv standalone output: they validate like the schema.

The generators write `ajv/dist/standalone` output with the default options and no edit. This test
compares each tracked validator with the same schema compiled in memory by ajv: verdict and error
list (instancePath, keyword, schemaPath, params) must be equal for every case of the baseline table.
The default options count the length of a string in code points, as the JSON Schema specification
says. Not claimed: any other counting of characters outside the basic plane.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import pytest
from test_studio_validator_baseline import baseline_cases, bundle_validators

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "src/studio"
pytestmark = pytest.mark.usefixtures("studio_assets")

COMPARE = """
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import map from "%(built)s/map.mjs";
import * as contract from "%(built)s/contract.mjs";
const require = createRequire("%(studio)s/package.json");
const Ajv = require("ajv").default;
const Ajv2020 = require("ajv/dist/2020.js").default;
const read = (name) => JSON.parse(readFileSync("%(root)s/schema/" + name, "utf8"));
const reference = { map: new Ajv().compile(read("studio-map-page.schema.json")) };
const six = new Ajv2020({ strict: false });
six.addSchema(read("archkeel-contract-6.schema.json"), "contract6");
const parts = [["interface", "Interface"], ["data_type", "DataType"], ["grant", "Grant"]];
for (const [kind, name] of parts) {
  reference[kind] = six.getSchema("contract6#/$defs/" + name);
}
const tracked = {
  map,
  interface: contract.validateInterface,
  data_type: contract.validateDataType,
  grant: contract.validateGrant,
};
const keep = (e) => [e.instancePath, e.keyword, e.schemaPath, e.params];
const cases = JSON.parse(readFileSync(process.argv[2], "utf8"));
const out = cases.map(([name, kind, value]) => {
  const now = tracked[kind](value) === true;
  const nowErrors = (tracked[kind].errors ?? []).map(keep);
  const then = reference[kind](value) === true;
  return [name, now, then, nowErrors, (reference[kind].errors ?? []).map(keep)];
});
console.log(JSON.stringify(out));
"""


def test_the_tracked_validators_answer_like_the_schema_compiled_in_memory(
    tmp_path: Path, core_binary: Path
) -> None:
    node = shutil.which("node")
    if node is None:
        pytest.skip("node runs the validators")
    cases, expected_valid = baseline_cases(tmp_path / "v6", core_binary)
    out = tmp_path / "compare"
    out.mkdir()
    bundle_validators(out)
    (out / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
    script = out / "compare.mjs"
    script.write_text(
        COMPARE % {"built": out.as_uri(), "studio": str(STUDIO), "root": str(ROOT)},
        encoding="utf-8",
    )
    done = subprocess.run(
        [node, str(script), str(out / "cases.json")], capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, done.stderr[-800:]
    rows = json.loads(done.stdout)
    assert len(rows) == len(cases)
    differing = [name for name, a, b, ae, be in rows if a != b or ae != be]
    assert not differing, differing
    assert {name for name, a, *_ in rows if a} == expected_valid
