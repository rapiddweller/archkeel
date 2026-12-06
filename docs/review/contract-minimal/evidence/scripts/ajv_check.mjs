// Second validator (test oracle only). usage: node ajv_check.mjs <contract dir>   (needs ajv 8 installed beside it; scratch use)
import Ajv2020 from "ajv/dist/2020.js";
import fs from "node:fs";
import path from "node:path";
const D = process.argv[2];
const schema = JSON.parse(fs.readFileSync(`${D}/contract.schema.json`, "utf8"));
const ajv = new Ajv2020({ strict: false, validateFormats: false });
ajv.addSchema(schema);
const entry = (n) => ajv.compile({ $ref: `${schema.$id}#/$defs/${n}` });
const root = entry("RootNode"), layout = entry("LayoutFile"), child = entry("ChildNode");
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
const check = (f, rel) => (rel === ".archkeel.json" ? root : rel.endsWith(".archkeel.layout.json") ? layout : child)(JSON.parse(fs.readFileSync(f, "utf8")));
const res = JSON.parse(fs.readFileSync(`${D}/examples/RESULTS.json`, "utf8"));
for (const name of Object.keys(res)) {
  const base = `${D}/examples/${name}`;
  let validOk = 0, validN = 0;
  for (const f of walk(`${base}/valid`)) { validN++; if (check(f, path.relative(`${base}/valid`, f))) validOk++; }
  let agree = 0;
  for (const r of res[name].structural) {
    const dir = `${base}/violations/${r.id}`; const f = walk(dir)[0];
    if (!check(f, path.relative(dir, f)) === r.structural_fails) agree++;
  }
  let semAccept = 0;
  for (const r of res[name].semantic) {
    const dir = `${base}/violations/${r.id}`;
    if (walk(dir).every((f) => check(f, path.relative(dir, f)))) semAccept++;
  }
  console.log(`[${name}] valid accepted ${validOk}/${validN}; structural violations rejected as python jsonschema ${agree}/${res[name].structural.length}; semantic violations accepted by the schema ${semAccept}/${res[name].semantic.length}`);
}
// engine dialect probe: the text hint must give the same answer in JavaScript as in Python and in the Rust reader
for (const [text, expected] of [["﻿", true], ["\u0085", false], [" ", false], ["\u001c", false], ["a", true]]) {
  const doc = { schema: "archkeel-contract-6", id: "x", responsibilities: [text] };
  const got = child(doc);
  console.log(`probe ${JSON.stringify(text)}: ajv ${got ? "accepts" : "refuses"}; expected ${expected ? "accepts" : "refuses"}${got === expected ? "" : "  MISMATCH"}`);
}
