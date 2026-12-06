"""Run prebuilt Core contract_v2 on the minimal tree: (a) as written (marker 6), (b) only the part that exists today (marker 5; the new keys removed).
usage: python core_run.py <contract dir>   (needs harness.py beside it)"""
import copy, json, pathlib, sys
HERE = pathlib.Path(sys.argv[1]); sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
V = HERE / "examples/minimal/valid"
tree = {str(p.relative_to(V)): json.load(open(p)) for p in V.rglob(".archkeel.json")}
NEW = ("provides", "types", "required_interfaces", "constants", "modules", "lifecycle")
def today(tree):
    sub = copy.deepcopy(tree)
    for d in sub.values():
        d["schema"] = "archkeel-contract-5"
        for k in NEW: d.pop(k, None)
        d.setdefault("forbidden_responsibilities", [])
        for r in d.get("requires", []):
            for k in ("modules", "uses", "obligation", "lifecycle"): r.pop(k, None)
    return sub
fmt = lambda d: "completed" if d["outcome"] == "completed" else "refused: " + "; ".join(f"[{i['kind']}] {i['message']}" for i in d["issues"][:2])
a, _ = harness.run(tree); b, _ = harness.run(today(tree))
out = {"valid tree as written (marker 6)": fmt(a), "only the part that exists today (marker 5, new keys removed)": fmt(b)}
json.dump(out, open(HERE / "examples/CORE-PROOF.json", "w"), indent=1); print(json.dumps(out, indent=1))
