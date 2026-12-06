"""Run prebuilt Core contract_v2 on the revised minimal tree: (a) as written, (b) only the part that exists today. usage: python core_run.py <contract dir>"""
import copy, json, pathlib, sys
HERE = pathlib.Path(sys.argv[1])
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
V = HERE / "examples/minimal/valid"
tree = {str(p.relative_to(V)): json.load(open(p)) for p in V.rglob(".archkeel.json")}
fmt = lambda d: "completed" if d["outcome"] == "completed" else "refused: " + "; ".join(f"[{i['kind']}] {i['path']}: {i['message']}" for i in d["issues"][:2])
a, _ = harness.run(tree)
sub = copy.deepcopy(tree)
for d in sub.values():
    for k in ("provides", "types", "required_interfaces", "presentation"):
        d.pop(k, None)
    d.setdefault("forbidden_responsibilities", [])
    for r in d.get("rules", []):
        r["provenance"] = ["README.md"]
        r["decided_by"] = "architect"
b, _ = harness.run(sub)
out = {"valid tree as written": fmt(a), "only the part that exists today": fmt(b)}
json.dump(out, open(HERE / "examples/minimal/CORE-PROOF.json", "w"), indent=1)
print(json.dumps(out, indent=1))
