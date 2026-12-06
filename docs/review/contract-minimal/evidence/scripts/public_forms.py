"""Do all real `public` entries of the four flat contracts fit the new forms? Entry with a colon -> `binding` of an item; entry without a colon -> `modules[]`.
usage: GRAMMAR_CHECK=<reader> python public_forms.py <contract dir> <repo root>"""
import json, os, pathlib, subprocess, sys, tempfile
from jsonschema import Draft202012Validator
D = pathlib.Path(sys.argv[1]); repo = pathlib.Path(sys.argv[2])
S = json.load(open(D / "contract.schema.json")); base = {k: v for k, v in S.items() if k != "$ref"}
V = Draft202012Validator({**base, "$ref": "#/$defs/ChildNode"})
entries = []
for f in ["native/architecture-contract.json", "studio/architecture-contract.json", "docs/architecture/target/shell-contract.json", "docs/architecture/target/browser-contract.json"]:
    for c in json.load(open(repo / f))["components"]:
        entries += c.get("public", [])
items = sorted({e for e in entries if ":" in e}); mods = sorted({e for e in entries if ":" not in e})
node = {"schema": "archkeel-contract-6", "id": "probe", "responsibilities": [], "modules": mods,
        "types": [{"kind": "opaque", "name": f"T{i}", "binding": b} for i, b in enumerate(items)]}
tmp = pathlib.Path(tempfile.mkdtemp()) / "n.json"; tmp.write_text(json.dumps(node))
reader = subprocess.check_output([os.environ["GRAMMAR_CHECK"], "check", "child", str(tmp)], text=True).split("\t")[1].strip()
res = {"entries": len(entries), "items_with_colon": len(items), "modules_without_colon": len(mods), "schema_errors": len(list(V.iter_errors(node))), "reader": reader}
json.dump(res, open(D / "evidence/public-forms.json", "w"), indent=1); print(res)
