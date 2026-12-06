// Second validator (test oracle only). usage: node ajv_check.mjs <contract dir>   (needs ajv 8 installed beside it; scratch use)
import Ajv2020 from "ajv/dist/2020.js";
import fs from "node:fs";
import path from "node:path";
const D = process.argv[2];
const schema = JSON.parse(fs.readFileSync(`${D}/contract.schema.json`, "utf8"));
const ajv = new Ajv2020({ strict: false });
ajv.addSchema(schema);
const root = ajv.compile({ $ref: `${schema.$id}#/$defs/RootNode` });
const child = ajv.compile({ $ref: `${schema.$id}#/$defs/ChildNode` });
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
const check = (f, rel) => (rel === ".archkeel.json" ? root : child)(JSON.parse(fs.readFileSync(f, "utf8")));
let validOk = 0, validN = 0;
for (const f of walk(`${D}/examples/minimal/valid`)) { validN++; if (check(f, path.relative(`${D}/examples/minimal/valid`, f))) validOk++; }
const res = JSON.parse(fs.readFileSync(`${D}/examples/minimal/RESULTS.json`, "utf8"));
let agree = 0;
for (const r of res.structural) {
  const dir = `${D}/examples/minimal/violations/${r.id}`;
  const f = walk(dir)[0];
  const rejected = !check(f, path.relative(dir, f));
  if (rejected === r.structural_fails) agree++;
}
let semAccept = 0;
for (const r of res.semantic) {
  const dir = `${D}/examples/minimal/violations/${r.id}`;
  if (walk(dir).every((f) => check(f, path.relative(dir, f)))) semAccept++;
}
console.log(`valid nodes accepted: ${validOk}/${validN}; structural violations rejected as python jsonschema: ${agree}/${res.structural.length}; semantic violations accepted by the schema: ${semAccept}/${res.semantic.length}`);
