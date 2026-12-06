"""A provider gains an operation: does an existing consumer's access widen? Computes the operations that each consumer of `eval` may call (the grant's `through`) before and after
`eval` adds `verification.new_operation`, and, for contrast, what the OLD default (an absent `through` = every operation of the provider) would have given.
usage: python reachability.py <contract dir>"""
import copy, json, pathlib, sys
D = pathlib.Path(sys.argv[1]); V = D / "examples/minimal/valid/native"
nodes = {n: json.load(open(V / n / ".archkeel.json")) for n in ("core", "report", "eval")}
def ops(provider): return sorted(f"{i['id']}.{o['name']}" for i in provider["provides"] for o in i["operations"] if o.get("lifecycle") != "planned")
def reach(consumers, provider, old_default=False):
    out = {}
    for c, n in consumers.items():
        g = next(g for g in n["requires"] if g["component"] == provider["id"])
        out[c] = ops(provider) if (old_default and "through" not in g) else sorted(g["through"])
    return out
cons = {k: nodes[k] for k in ("core", "report")}
before = reach(cons, nodes["eval"])
ev2 = copy.deepcopy(nodes["eval"]); next(i for i in ev2["provides"] if i["id"] == "verification")["operations"].append({"name": "new_operation"})
after = reach(cons, ev2)
legacy_cons = copy.deepcopy(cons)
for n in legacy_cons.values():
    for g in n["requires"]:
        if g["component"] == "eval": g.pop("through")          # the OLD grammar: absent `through` = all operations
legacy_before, legacy_after = reach(legacy_cons, nodes["eval"], True), reach(legacy_cons, ev2, True)
res = {"eval_operations_before": len(ops(nodes["eval"])), "eval_operations_after": len(ops(ev2)),
       "narrow_grants": {c: {"before": len(before[c]), "after": len(after[c]), "unchanged": before[c] == after[c], "new_operation_reachable": "verification.new_operation" in after[c]} for c in cons},
       "old_default": {c: {"before": len(legacy_before[c]), "after": len(legacy_after[c]), "widened_silently": legacy_before[c] != legacy_after[c], "new_operation_reachable": "verification.new_operation" in legacy_after[c]} for c in cons}}
json.dump(res, open(D / "evidence/reachability.json", "w"), indent=1); print(json.dumps(res, indent=1))
