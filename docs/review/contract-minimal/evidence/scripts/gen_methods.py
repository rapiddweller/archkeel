"""Make the `methods` of the Eval example from the real signatures (rustdoc JSON of archkeel-eval). Receiver `self` is not a parameter.
usage: python gen_methods.py <archkeel_eval.json> <out.json>"""
import json, sys
sys.path.insert(0, __file__.rsplit("/", 1)[0]); import rustsig
d = rustsig.Doc(json.load(open(sys.argv[1])))
WANT = {"Evaluated": ["into_parts"], "Outcome": ["rule", "result", "gap", "decision", "violations", "declared_reach", "kind", "unused_allowances"], "Decision": ["reason"],
        "RuleResult": ["conformity"], "RunOutcome": ["status", "pass", "scope", "scope_holds"], "WindowApprovals": ["get", "rejected"], "Violation": ["id"], "Inventory": ["violations"]}
out = {}
for tname, ms in WANT.items():
    ty = next(i for i in d.idx.values() if i.get("name") == tname and i.get("crate_id") == 0 and any(k in i["inner"] for k in ("struct", "enum")))
    kind = "struct" if "struct" in ty["inner"] else "enum"
    meths = {}
    for im in ty["inner"][kind]["impls"]:
        imp = d.idx[str(im)]["inner"]["impl"]
        if imp.get("trait"): continue
        for it in imp["items"]:
            f = d.idx[str(it)]
            if "function" in f["inner"]: meths[f["name"]] = f["inner"]["function"]["sig"]
    out[tname] = []
    for m in ms:
        sig = meths[m]; notes = []
        params = [{"name": n, "type": d.conv(t, notes)} for n, t in sig["inputs"] if n != "self"]
        ret = d.conv(sig["output"], notes) if sig.get("output") else "unit"
        if notes:  # impl Trait or a generic: no exact form, so the signature stays undeclared (a coverage gap)
            out[tname].append({"name": m}); print("UNDECLARED", tname, m, notes); continue
        out[tname].append({"name": m, "signature": {"parameters": params, "returns": ret}})
json.dump(out, open(sys.argv[2], "w"), indent=1)
for t, ms in out.items():
    for m in ms: print(t, m["name"], json.dumps(m.get("signature")))
