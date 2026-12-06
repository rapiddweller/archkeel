"""D05 control: the compiler's own item list of archkeel-model, private items included (rustdoc JSON), searched by typed name, not by text in source.
Produce the JSON: cd native && RUSTC_BOOTSTRAP=1 cargo rustdoc --offline -p archkeel-model --lib -- -Z unstable-options --output-format json --document-private-items
usage: python model_items.py <archkeel_model.json> <out.json>"""
import json, re, sys
d = json.load(open(sys.argv[1])); idx = d["index"]
hits = sorted({(i.get("name"), next(iter(i["inner"]))) for i in idx.values() if re.search(r"permi|grant|allow|authori", i.get("name") or "", re.I)})
imp = next(i for i in idx.values() if i.get("name") == "Import" and "struct" in i["inner"])
fields = [idx[str(f)]["name"] for f in imp["inner"]["struct"]["kind"]["plain"]["fields"]]
out = {"items_in_model": len(idx), "items_named_permit_grant_allow_authori": [list(h) for h in hits], "Import_fields": fields}
json.dump(out, open(sys.argv[2], "w"), indent=1); print(json.dumps(out))
