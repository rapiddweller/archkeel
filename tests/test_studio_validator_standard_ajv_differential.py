# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Investigation: standard ajv standalone output gives the same answers as the tracked validators.

The tracked validators are standalone ajv output with three edits (`studio/portable-validator.mjs`
and `studio/generate-contract.mjs`). This test generates the STANDARD standalone output with the
default options (no `unicode: false`), lets esbuild resolve `ajv/dist/runtime/*` as installed
packages, and runs every case of the baseline table through both. It compares the verdict and
the error list (instancePath, keyword, schemaPath, params). Not claimed: strings with characters
outside the basic plane near a length bound (the tracked files count UTF-16 units; the standard
output counts code points).
"""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import pytest
from test_studio_validator_baseline import baseline_cases

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "studio"
ASSETS = ROOT / "src/archkeel/cli/assets"
pytestmark = pytest.mark.usefixtures("studio_assets")

GENERATE = """
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const [studio, root, out] = process.argv.slice(2);
const require = createRequire(studio + "/package.json");
const Ajv = require("ajv").default;
const Ajv2020 = require("ajv/dist/2020.js").default;
const standalone = require("ajv/dist/standalone").default;
const options = { code: { source: true, esm: true } };
const read = (name) => JSON.parse(readFileSync(root + "/schema/" + name, "utf8"));
const map = new Ajv(options);
writeFileSync(out + "/map.js", standalone(map, map.compile(read("studio-map-page.schema.json"))));
const contract = new Ajv2020({ ...options, strict: false });
contract.addSchema(read("archkeel-contract-6.schema.json"), "contract6");
writeFileSync(out + "/contract.js", standalone(contract, {
  validateInterface: "contract6#/$defs/Interface",
  validateDataType: "contract6#/$defs/DataType",
  validateGrant: "contract6#/$defs/Grant",
}));
"""

COMPARE = """
import { readFileSync } from "node:fs";
import tracked from "%(assets)s/api/map-page-validate.js";
import { lastErrors as mapErrors } from "%(assets)s/api/map-page-validate.js";
import * as contract from "%(assets)s/design-interface/contract-validate.js";
import standardMap from "%(out)s/map.bundle.mjs";
import * as standard from "%(out)s/contract.bundle.mjs";
const cases = JSON.parse(readFileSync(process.argv[2], "utf8"));
const keep = (e) => [e.instancePath, e.keyword, e.schemaPath, e.params];
const flat = (errors) => (errors ?? []).map(keep);
const read = (f) => f.errors;
const pairs = {
  map: [tracked, mapErrors, standardMap, read],
  interface: [contract.validateInterface, contract.lastErrors, standard.validateInterface, read],
  data_type: [contract.validateDataType, contract.lastErrors, standard.validateDataType, read],
  grant: [contract.validateGrant, contract.lastErrors, standard.validateGrant, read],
};
const out = cases.map(([name, kind, value]) => {
  const [now, nowErrors, next, nextErrors] = pairs[kind];
  const a = now(value) === true;
  const aErrors = flat(nowErrors());
  const b = next(value) === true;
  const bErrors = flat(nextErrors(next));
  return [name, a, b, aErrors, bErrors];
});
console.log(JSON.stringify(out));
"""


def _bundle(out: Path) -> None:
    node = shutil.which("node")
    esbuild = STUDIO / "node_modules/.bin/esbuild"
    if node is None or not esbuild.is_file():
        pytest.skip("node and the Studio packages are needed")
    (out / "generate.mjs").write_text(GENERATE, encoding="utf-8")
    subprocess.run([node, str(out / "generate.mjs"), str(STUDIO), str(ROOT), str(out)], check=True)
    for name in ("map", "contract"):
        subprocess.run(
            [
                str(esbuild),
                str(out / f"{name}.js"),
                "--bundle",
                "--format=esm",
                f"--outfile={out / name}.bundle.mjs",
            ],
            check=True,
            capture_output=True,
            env={"NODE_PATH": str(STUDIO / "node_modules"), "PATH": "/usr/bin:/bin"},
        )


def test_standard_ajv_output_answers_like_the_tracked_validators(
    tmp_path: Path, core_binary: Path
) -> None:
    cases, expected_valid = baseline_cases(tmp_path / "v6", core_binary)
    out = tmp_path / "standard"
    out.mkdir()
    _bundle(out)
    (out / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
    script = out / "compare.mjs"
    script.write_text(COMPARE % {"assets": ASSETS.as_uri(), "out": out.as_uri()}, encoding="utf-8")
    done = subprocess.run(
        ["node", str(script), str(out / "cases.json")], capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, done.stderr[-800:]
    rows = json.loads(done.stdout)
    assert len(rows) == len(cases)
    differing = [name for name, a, b, ae, be in rows if a != b or ae != be]
    assert not differing, differing
    assert {name for name, a, *_ in rows if a} == expected_valid
    assert sum(1 for _, a, *_ in rows if not a) == len(cases) - len(expected_valid)
