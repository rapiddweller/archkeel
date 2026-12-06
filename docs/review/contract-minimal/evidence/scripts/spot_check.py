"""SPOT and inventory checks on the example trees.
(1) no derived key is stored (parent, path, public, packages, publishes, calls, references, edges): the schema refuses them; here: no example file carries one;
(2) every data type is declared once: no type name is declared in two components of one tree;
(3) EXPORTED SYMBOLS ARE AN INVENTORY, NOT THE AUTHORIZED API: the root exports of archkeel-eval (rustdoc JSON) against the Eval example: exported but not provided (observed, unauthorized),
    provided but not exported (a claim without a symbol), provided and exported. Nothing is copied from the export list into the contract.
usage: python spot_check.py <contract dir> <archkeel_eval.json> <out prefix>"""
import json, pathlib, sys
D = pathlib.Path(sys.argv[1]); rd = json.load(open(sys.argv[2])); OUT = sys.argv[3]; idx = rd["index"]
DERIVED = {"parent", "path", "public", "packages", "publishes", "calls", "references", "edges", "uml", "relationships", "imports"}
res = {"derived_keys_found": [], "duplicate_types": []}
for tree in ("minimal", "studio", "slice", "slice-studio", "map-page"):
    owners = {}
    for f in sorted((D / "examples" / tree / "valid").rglob(".archkeel.json")):
        d = json.load(open(f))
        for k in d:
            if k in DERIVED: res["derived_keys_found"].append([tree, str(f.relative_to(D)), k])
        for t in d.get("types", []): owners.setdefault(t["name"], []).append(d["id"])
    for n, o in owners.items():
        if len(o) > 1: res["duplicate_types"].append([tree, n, o])
root = next(i for i in idx.values() if i.get("crate_id") == 0 and "module" in i["inner"] and i.get("name") == "archkeel_eval")
exported = {"type": set(), "function": set(), "other": set()}
for it in root["inner"]["module"]["items"]:
    i = idx[str(it)]; k = next(iter(i["inner"]))
    if k == "use":
        tgt = idx.get(str(i["inner"]["use"].get("id"))); name = i["inner"]["use"]["name"]
        if tgt is None: exported["other"].add(name); continue
        k = next(iter(tgt["inner"]))
    else: name = i.get("name")
    if i.get("visibility") != "public": continue
    (exported["type"] if k in ("struct", "enum", "trait", "type_alias", "union") else exported["function"] if k == "function" else exported["other"]).add(name)
ev = json.load(open(D / "examples/minimal/valid/native/eval/.archkeel.json"))
prov_ops = {o["name"] for i in ev["provides"] for o in i["operations"] if o.get("lifecycle") != "planned"}
prov_types = {t["name"] for t in ev["types"] if t.get("lifecycle") != "planned"}
res["eval"] = {
 "exported_functions": len(exported["function"]), "provided_operations": len(prov_ops),
 "functions_exported_not_provided": sorted(exported["function"] - prov_ops), "operations_provided_not_exported": sorted(prov_ops - exported["function"]),
 "exported_types": len(exported["type"]), "provided_types": len(prov_types),
 "types_exported_not_provided": sorted(exported["type"] - prov_types), "types_provided_not_exported": sorted(prov_types - exported["type"])}
json.dump(res, open(OUT + ".json", "w"), indent=1)
e = res["eval"]
with open(OUT + ".md", "w") as f:
    f.write(f"Derived keys stored in any example file: **{len(res['derived_keys_found'])}**. Type names declared in two components of one tree: **{len(res['duplicate_types'])}**.\n\n")
    f.write(f"Eval, root exports (rustdoc, a2deb2e0b) against the example: functions exported {e['exported_functions']}, provided {e['provided_operations']}; types exported {e['exported_types']}, provided (current) {e['provided_types']}.\n\n")
    f.write("| Class | Items | Report |\n|---|---|---|\n")
    f.write(f"| function exported, **not provided** | {', '.join('`'+x+'`' for x in e['functions_exported_not_provided']) or '–'} | **observed, unauthorized**: listed as an unprovided export; a use of it is a violation (`PrivateImport`) |\n")
    f.write(f"| operation provided, **not exported** | {', '.join('`'+x+'`' for x in e['operations_provided_not_exported']) or '–'} | a claim without a symbol: FAIL if built (SM14, S7), UNKNOWN if the collector has no export evidence, allowed only with `lifecycle: planned` |\n")
    f.write(f"| type exported, **not provided** | {', '.join('`'+x+'`' for x in e['types_exported_not_provided']) or '–'} | observed, unauthorized |\n")
    f.write(f"| type provided, **not exported** at the crate root | {', '.join('`'+x+'`' for x in e['types_provided_not_exported']) or '–'} | a claim without a root symbol: reported (the type may be reachable only through another item) |\n")
print(json.dumps(res["eval"], indent=0)[:900]); print(len(res["derived_keys_found"]), len(res["duplicate_types"]))
