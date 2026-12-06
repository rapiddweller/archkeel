"""Compare every declared operation, method, record field and enumeration value of the example trees with the REAL source at a2deb2e0b.
Identities are QUALIFIED: `model.Reason` must be the type of archkeel-model; an unqualified name must be a type of the crate itself.
Results: match | MISMATCH | GAP (a generic, `impl Trait`, an inferred or unverifiable type: never an exact match; Eval would report UNKNOWN, never PASS) | handle (opaque) | not compared (PROPOSED, lifecycle planned).
Rust: rustdoc JSON of archkeel-eval. Python and TypeScript: `ast` and a regex on the named source lines. Negative controls at the end must give MISMATCH or GAP.
usage: python sigcheck.py <contract dir> <archkeel_eval.json> <repo root> <out prefix>"""
import ast, copy, json, pathlib, re, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent)); import rustsig
D = pathlib.Path(sys.argv[1]); DOC = rustsig.Doc(json.load(open(sys.argv[2]))); REPO = pathlib.Path(sys.argv[3]); OUT = sys.argv[4]
IDX = DOC.idx


def named(name, kind):
    return next((i for i in IDX.values() if i.get("name") == name and kind in i["inner"] and i.get("crate_id") == 0), None)


def inherent(ty, kind):
    out = {}
    for im in ty["inner"][kind]["impls"]:
        imp = IDX[str(im)]["inner"]["impl"]
        if imp.get("trait"): continue
        for it in imp["items"]:
            f = IDX[str(it)]
            if "function" in f["inner"]: out[f["name"]] = f["inner"]["function"]["sig"]
    return out


def compare_sig(decl, sig):
    """-> (result, detail). `decl` is the declared signature object or None."""
    if decl is None: return "GAP", "no signature written (undeclared)"
    notes, bad = [], []
    ins = [(n, t) for n, t in sig["inputs"] if n != "self"]; dp = decl["parameters"]
    if len(ins) != len(dp): bad.append(f"parameter count: declared {len(dp)}, source {len(ins)}")
    wild = False
    for (rn, rt), p in zip(ins, dp):
        real = DOC.conv(rt, notes)
        if rn.startswith("("): notes.append(f"{p['name']} is the destructuring pattern {rn} in the source (alias)")
        elif rn != p["name"]: bad.append(f"name {p['name']} vs source {rn}")
        if rustsig.has_wild(real): wild = True
        elif not rustsig.same(p["type"], real): bad.append(f"{p['name']}: declared {json.dumps(p['type'])} vs source {json.dumps(real)}")
    out = DOC.conv(sig["output"], notes) if sig.get("output") else "unit"
    if rustsig.has_wild(out): wild = True
    elif not rustsig.same(decl["returns"], out): bad.append(f"returns: declared {json.dumps(decl['returns'])} vs source {json.dumps(out)}")
    if bad: return "MISMATCH", "; ".join(bad)
    if wild: return "GAP", "not an exact match: " + ", ".join(sorted(set(n for n in notes if n.startswith(("generic", "impl"))))) + " in the source; the declared form is one instantiation"
    return "match", "; ".join(sorted(set(notes)))


rows = []
def row(tree, comp, what, state, result, detail=""): rows.append({"tree": tree, "component": comp, "item": what, "state": state, "result": result, "detail": detail})


def check_ops(tree, ev):
    for i in ev.get("provides", []):
        for o in i["operations"]:
            what = f"{i['id']}.{o['name']}"
            if o.get("lifecycle") == "planned": row(tree, "eval", what, "PROPOSED", "not compared", "no code yet"); continue
            fn = next((f["inner"]["function"]["sig"] for f in IDX.values() if f.get("name") == o["name"] and "function" in f["inner"] and f.get("crate_id") == 0), None)
            if fn is None: row(tree, "eval", what, "CURRENT", "MISMATCH", "no public function of that name"); continue
            r, d = compare_sig(o.get("signature"), fn); row(tree, "eval", what, "CURRENT", r, d)
    for t in ev.get("types", []):
        if t.get("lifecycle") == "planned": row(tree, "eval", f"type {t['name']}", "PROPOSED", "not compared"); continue
        kind = {"record": "struct", "enumeration": "enum", "opaque": None}[t["kind"]]
        ty = named(t["name"], kind) if kind else next((i for i in IDX.values() if i.get("name") == t["name"] and i.get("crate_id") == 0 and any(k in i["inner"] for k in ("struct", "enum"))), None)
        for m in t.get("methods", []):
            meths = inherent(ty, "struct" if "struct" in ty["inner"] else "enum") if ty else {}
            if m["name"] not in meths: row(tree, "eval", f"method {t['name']}.{m['name']}", "CURRENT", "MISMATCH", "no public method of that name"); continue
            r, d = compare_sig(m.get("signature"), meths[m["name"]]); row(tree, "eval", f"method {t['name']}.{m['name']}", "CURRENT", r, d)
        if t["kind"] == "opaque": row(tree, "eval", f"type {t['name']}", "CURRENT", "handle", "opaque: nothing to compare"); continue
        if ty is None: row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH", "no public item"); continue
        bad = []; notes = []; gap = []
        def cmp(label, decl, rt):
            real = DOC.conv(rt, notes)
            if rustsig.has_wild(real): gap.append(label)
            elif not rustsig.same(decl, real): bad.append(f"{label}: declared {json.dumps(decl)} vs source {json.dumps(real)}")
        if t["kind"] == "record":
            k = ty["inner"]["struct"]["kind"]; fs = {IDX[str(f)]["name"]: IDX[str(f)]["inner"]["struct_field"] for f in k["plain"]["fields"]}
            for f in t["fields"]:
                if f["name"] not in fs: bad.append(f"field {f['name']} missing in source")
                else: cmp(f["name"], f["type"], fs[f["name"]])
        else:
            vs = {}
            for v in ty["inner"]["enum"]["variants"]:
                vi = IDX[str(v)]; k = vi["inner"]["variant"]["kind"]
                vs[vi["name"]] = None if k == "plain" else ({"value": IDX[str(k["tuple"][0])]["inner"]["struct_field"]} if "tuple" in k else {IDX[str(f)]["name"]: IDX[str(f)]["inner"]["struct_field"] for f in k["struct"]["fields"]})
            dv = {(v if isinstance(v, str) else v["name"]): (None if isinstance(v, str) else {f["name"]: f["type"] for f in v["fields"]}) for v in t["values"]}
            if set(dv) != set(vs): bad.append(f"values: declared {sorted(dv)} vs source {sorted(vs)}")
            for n, fl in dv.items():
                if n in vs and fl is not None and vs[n] is not None:
                    for fn_, ft in fl.items():
                        if fn_ not in vs[n]: bad.append(f"{n}.{fn_} missing in source")
                        else: cmp(f"{n}.{fn_}", ft, vs[n][fn_])
                elif n in vs and (fl is None) != (vs[n] is None): bad.append(f"{n}: fields declared {fl is not None}, source {vs[n] is not None}")
        row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH" if bad else ("GAP" if gap else "match"), "; ".join(bad) or ("not an exact match: generic parameter in " + ", ".join(gap) + "; the declared form is one instantiation" if gap else ""))


for tree in ("minimal", "slice"):
    check_ops(tree, json.load(open(D / "examples" / tree / "valid/native/eval/.archkeel.json")))

# Python: explorer_queries.query
src = ast.parse((REPO / "src/archkeel/explorer_queries.py").read_text())
q = next(n for n in src.body if isinstance(n, ast.FunctionDef) and n.name == "query")
real = [(a.arg, ast.unparse(a.annotation)) for a in q.args.args + q.args.kwonlyargs]
o = json.load(open(D / "examples/studio/valid/src/archkeel/query/.archkeel.json"))["provides"][0]["operations"][0]
PYMAP = {"Path": "text", "str": "text", "Row": "Row", "SnapshotIdentity | None": {"optional": "explorer-store.SnapshotIdentity"}, "MapScopePages | None": {"optional": "MapScopePages"}}
bad = []
if [p["name"] for p in o["signature"]["parameters"]] != [a for a, _ in real]: bad.append("parameter names differ")
for (n, ann), p in zip(real, o["signature"]["parameters"]):
    if not rustsig.same(p["type"], PYMAP.get(ann, ann)): bad.append(f"{n}: declared {json.dumps(p['type'])} vs source {ann}")
if not rustsig.same(o["signature"]["returns"], PYMAP.get(ast.unparse(q.returns), "?")): bad.append("returns differs")
row("studio", "shared-query", "query.query (explorer_queries.py)", "CURRENT", "MISMATCH" if bad else "match", "; ".join(bad) or "Path→text, `X | None`→optional; keyword-only parameters kept in order; `SnapshotIdentity` is imported from the store (`explorer-store`)")


def ts(path, pat, comp, what, result_if_found, note):
    t = (REPO / path).read_text(); m = re.search(pat, t)
    row("studio", comp, what, "CURRENT", result_if_found if m else "MISMATCH", note if m else f"pattern not found in {path}")


ts("studio/src/shell/use-design-scope.ts", r"export function useDesignScope\(workspace: Workspace\)", "studio-shell", "scope.useDesignScope", "GAP", "the parameter `workspace: Workspace` matches; the return type is **inferred** in the source, so the declared `DesignScope` is not verified")
ts("studio/src/design/declared-interface.ts", r"export function derivedInterfaceId\(providerId: string\): DerivedInterfaceId", "design-interface", "interface.derivedInterfaceId", "GAP", "the parameter matches (`string` → text); the result `DerivedInterfaceId` is a template-literal string type: declared `text` is not exact")
ts("studio/src/whiteboard/layout.ts", r"layout\(graph: ElkNode\): Promise<ElkNode>", "report-placement", "layout.layout", "match", "`Promise<ElkNode>` → `async: true`, returns ElkNode (declared in a `Window` interface, not in the library file)")
ts("studio/src/studio-api.ts", r"async function request\(\s*operation: string, args: Record<string, string \| number \| null \| undefined> = \{\},\s*\): Promise<unknown>", "shell-http", "http.api_request (client side)", "GAP", "the client returns `Promise<unknown>`: the declared reply `Row` and the rejection `text` (`errors`) are not verified by the source; the client throws `Error(await response.text())`")
t = (REPO / "src/archkeel/cli/core_explorer_http.py").read_text()
row("studio", "shell-http", "http.api_request (server side)", "CURRENT", "GAP" if "def _api(self, operation: str, query_string: str)" in t else "MISMATCH",
    "`_Browse._api(operation: str, query_string: str)` (core_explorer_http.py:262) serves `GET /api/v1/{operation}`; the route is not a public Python item: no binding, and the reply type is not in a signature")

# negative controls: the comparison must NOT pass these
ev = json.load(open(D / "examples/minimal/valid/native/eval/.archkeel.json"))
def op(n): return next(o for i in ev["provides"] for o in i["operations"] if o["name"] == n)
def sigof(n): return next(f["inner"]["function"]["sig"] for f in IDX.values() if f.get("name") == n and "function" in f["inner"] and f.get("crate_id") == 0)
neg = []
m = copy.deepcopy(op("shape")["signature"]); m["parameters"][1]["type"] = "contract.RuleKind"; neg.append(("shape: `rule` declared as RuleKind (the known error)", compare_sig(m, sigof("shape")), "MISMATCH"))
m = copy.deepcopy(op("decide_reach")["signature"]); m["parameters"][2]["type"] = "contract.Settings"; neg.append(("decide_reach: `settings` declared in the wrong component (contract.Settings, source: model.Settings)", compare_sig(m, sigof("decide_reach")), "MISMATCH"))
m = copy.deepcopy(op("decide_reach")["signature"]); m["parameters"][0]["type"] = "Contract"; neg.append(("decide_reach: `contract` declared unqualified (a type of eval, source: contract.Contract)", compare_sig(m, sigof("decide_reach")), "MISMATCH"))
neg.append(("decide_system: generic `T` and `impl IntoIterator` (declared with one instantiation)", compare_sig(op("decide_system")["signature"], sigof("decide_system")), "GAP"))
neg.append(("a signature left out", compare_sig(None, sigof("shape")), "GAP"))
negrows = [{"control": c, "result": r[0], "expected": e, "ok": r[0] == e, "detail": r[1][:160]} for c, r, e in neg]

json.dump({"rows": rows, "negative_controls": negrows}, open(OUT + ".json", "w"), indent=1)
with open(OUT + ".md", "w") as f:
    f.write("Identities are qualified. `GAP` = not an exact match (generic, `impl Trait`, inferred or unverifiable type): Eval would report UNKNOWN, never PASS.\n\n| Tree | Component | Item | State | Result | Detail |\n|---|---|---|---|---|---|\n")
    for r in rows: f.write(f"| {r['tree']} | {r['component']} | `{r['item']}` | {r['state']} | {r['result']} | {r['detail']} |\n")
    f.write("\n## Negative controls (the comparison must not pass these)\n\n| Control | Result | Expected | Ok |\n|---|---|---|---|\n")
    for n in negrows: f.write(f"| {n['control']} | {n['result']} | {n['expected']} | {'yes' if n['ok'] else 'NO'} |\n")
from collections import Counter
c = Counter(r["result"] for r in rows)
print(dict(c), "negative controls ok:", sum(n["ok"] for n in negrows), "of", len(negrows)); [print("MISMATCH", r) for r in rows if r["result"] == "MISMATCH"]
