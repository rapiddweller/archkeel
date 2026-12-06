"""Compare every declared operation signature, record field and enumeration value of the example trees with the REAL source at a2deb2e0b.
Rust: rustdoc JSON of archkeel-eval (cargo rustdoc --offline -p archkeel-eval --lib -- -Z unstable-options --output-format json --document-private-items).
Python and TypeScript: `ast` and a regex on the named source lines. An operation with lifecycle `planned` is a PROPOSED signature and is not compared.
usage: python sigcheck.py <contract dir> <archkeel_eval.json> <repo root> <out prefix>"""
import ast, json, pathlib, re, sys
D = pathlib.Path(sys.argv[1]); RD = json.load(open(sys.argv[2])); REPO = pathlib.Path(sys.argv[3]); OUT = sys.argv[4]
IDX = RD["index"]
INT = {"u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize"}


def args_of(path):
    a = path.get("args") or {}
    return [x["type"] for x in (a.get("angle_bracketed", {}).get("args") or []) if "type" in x]


def conv(t, notes):
    if "primitive" in t:
        p = t["primitive"]
        return "bool" if p == "bool" else "integer" if p in INT else "number" if p in ("f32", "f64") else "text" if p in ("str", "char") else p
    if "borrowed_ref" in t:
        return conv(t["borrowed_ref"]["type"], notes)
    if "tuple" in t:
        return "unit" if not t["tuple"] else {"tuple": [conv(x, notes) for x in t["tuple"]]}
    if "slice" in t:
        return {"list": conv(t["slice"], notes)}
    if "array" in t:
        n = int(t["array"]["len"]); e = conv(t["array"]["type"], notes)
        return {"tuple": [e] * n}
    if "generic" in t:
        notes.append(f"generic {t['generic']}")
        return "*"
    if "impl_trait" in t:
        for b in t["impl_trait"]:
            tp = b.get("trait_bound", {}).get("trait", {})
            if tp.get("path", "").endswith("IntoIterator"):
                item = next((c for c in (tp.get("args", {}).get("angle_bracketed", {}).get("constraints") or [])), None)
                notes.append("impl IntoIterator")
                return {"list": conv(item["binding"]["equality"]["type"], notes)}
        return "?impl"
    if "resolved_path" in t:
        rp = t["resolved_path"]; name = rp["path"].split("::")[-1]; a = args_of(rp)
        if name == "Option": return {"optional": conv(a[0], notes)}
        if name in ("Vec", "VecDeque", "BTreeSet", "HashSet"): return {"list": conv(a[0], notes)}
        if name in ("BTreeMap", "HashMap"): return {"map": [conv(a[0], notes), conv(a[1], notes)]}
        if name == "Result": return {"result": [conv(a[0], notes), conv(a[1], notes)]}
        if name in ("Box", "Arc", "Rc", "Cow"): return conv(a[0], notes)
        if name in ("String", "Path", "PathBuf", "str"): return "text"
        return name
    if "qualified_path" in t:
        return t["qualified_path"]["name"]
    return "?"


def norm(x):
    if isinstance(x, str):
        return x.split(".")[-1]
    if isinstance(x, list):
        return [norm(i) for i in x]
    return {k: norm(v) for k, v in x.items()}


def same(decl, real):
    if real == "*":
        return True
    decl = norm(decl)
    if isinstance(decl, str) or isinstance(real, str):
        return decl == real
    if decl.keys() != real.keys():
        return False
    k = next(iter(decl))
    dv, rv = decl[k], real[k]
    if isinstance(dv, list):
        return len(dv) == len(rv) and all(same(a, b) for a, b in zip(dv, rv))
    return same(dv, rv)


def fn_sig(name):
    for i in IDX.values():
        if i.get("name") == name and "function" in i["inner"] and i.get("crate_id") == 0:
            return i["inner"]["function"]["sig"]
    return None


def adt(name, kind):
    for i in IDX.values():
        if i.get("name") == name and kind in i["inner"] and i.get("crate_id") == 0:
            return i
    return None


def struct_fields(i):
    k = i["inner"]["struct"]["kind"]
    return {IDX[str(f)]["name"]: IDX[str(f)]["inner"]["struct_field"] for f in k["plain"]["fields"]} if "plain" in k else {}


def variants(i):
    out = {}
    for v in i["inner"]["enum"]["variants"]:
        vi = IDX[str(v)]; k = vi["inner"]["variant"]["kind"]
        if k == "plain": out[vi["name"]] = None
        elif "tuple" in k: out[vi["name"]] = {"value": IDX[str(k["tuple"][0])]["inner"]["struct_field"]} if k["tuple"][0] is not None else None
        else: out[vi["name"]] = {IDX[str(f)]["name"]: IDX[str(f)]["inner"]["struct_field"] for f in k["struct"]["fields"]}
    return out


rows = []
def row(tree, comp, what, state, result, detail=""):
    rows.append({"tree": tree, "component": comp, "item": what, "state": state, "result": result, "detail": detail})


def op_of(d):
    for i in d.get("provides", []):
        for o in i["operations"]:
            yield i["id"], o


for tree in ("minimal", "slice"):
    ev = json.load(open(D / "examples" / tree / "valid/native/eval/.archkeel.json"))
    for iid, o in op_of(ev):
        what = f"{iid}.{o['name']}"
        if o.get("lifecycle") == "planned":
            row(tree, "eval", what, "PROPOSED", "not compared", "no code yet; the signature is a proposal"); continue
        sig = fn_sig(o["name"])
        if sig is None:
            row(tree, "eval", what, "CURRENT", "MISMATCH", "no public function of that name"); continue
        if "signature" not in o:
            row(tree, "eval", what, "CURRENT", "undeclared", "no signature written (coverage gap)"); continue
        notes = []; bad = []
        ins = sig["inputs"]; dp = o["signature"]["parameters"]
        if len(ins) != len(dp): bad.append(f"parameter count: declared {len(dp)}, source {len(ins)}")
        for (rn, rt), p in zip(ins, dp):
            if rn.startswith("("): notes.append(f"parameter {p['name']} is the destructuring pattern {rn} in the source (alias)")
            elif rn != p["name"]: bad.append(f"name {p['name']} vs source {rn}")
            if not same(p["type"], conv(rt, notes)): bad.append(f"{p['name']}: declared {json.dumps(p['type'])} vs source {json.dumps(conv(rt, notes))}")
        out = conv(sig["output"], notes) if sig.get("output") else "unit"
        if not same(o["signature"]["returns"], out): bad.append(f"returns: declared {json.dumps(o['signature']['returns'])} vs source {json.dumps(out)}")
        row(tree, "eval", what, "CURRENT", "MISMATCH" if bad else "match", "; ".join(bad) or ("match, with " + ", ".join(sorted(set(notes))) if notes else ""))
    for t in ev.get("types", []):
        i = adt(t["name"], "struct" if t["kind"] == "record" else "enum") if t["kind"] != "opaque" else None
        if t.get("lifecycle") == "planned":
            row(tree, "eval", f"type {t['name']}", "PROPOSED", "not compared"); continue
        if t["kind"] == "record":
            if i is None: row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH", "no public struct"); continue
            fs = struct_fields(i); bad = []; notes = []
            for f in t["fields"]:
                if f["name"] not in fs: bad.append(f"field {f['name']} missing in source"); continue
                if not same(f["type"], conv(fs[f["name"]], notes)): bad.append(f"{f['name']}: declared {json.dumps(f['type'])} vs source {json.dumps(conv(fs[f['name']], notes))}")
            extra = sorted(set(fs) - {f["name"] for f in t["fields"]})
            row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH" if bad else "match", "; ".join(bad) or (f"public fields not declared: {', '.join(extra)}" if extra else ""))
        elif t["kind"] == "enumeration":
            if i is None: row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH", "no public enum"); continue
            vs = variants(i); bad = []; notes = []
            dv = {(v if isinstance(v, str) else v["name"]): (None if isinstance(v, str) else {f["name"]: f["type"] for f in v["fields"]}) for v in t["values"]}
            if set(dv) != set(vs): bad.append(f"values: declared {sorted(dv)} vs source {sorted(vs)}")
            for n, fl in dv.items():
                if n in vs and fl is not None and vs[n] is not None:
                    for fn_, ft in fl.items():
                        if fn_ not in vs[n]: bad.append(f"{n}.{fn_} missing in source")
                        elif not same(ft, conv(vs[n][fn_], notes)): bad.append(f"{n}.{fn_}: declared {json.dumps(ft)} vs source {json.dumps(conv(vs[n][fn_], notes))}")
                elif n in vs and (fl is None) != (vs[n] is None): bad.append(f"{n}: fields declared {fl is not None}, source {vs[n] is not None}")
            row(tree, "eval", f"type {t['name']}", "CURRENT", "MISMATCH" if bad else "match", "; ".join(bad))
        else:
            row(tree, "eval", f"type {t['name']}", "CURRENT", "handle", "opaque: nothing to compare")

# Python: explorer_queries.query
src = ast.parse((REPO / "src/archkeel/explorer_queries.py").read_text())
q = next(n for n in src.body if isinstance(n, ast.FunctionDef) and n.name == "query")
real = [(a.arg, ast.unparse(a.annotation)) for a in q.args.args + q.args.kwonlyargs]
st = json.load(open(D / "examples/studio/valid/src/archkeel/query/.archkeel.json"))
o = st["provides"][0]["operations"][0]
PYMAP = {"Path": "text", "str": "text", "Row": "Row", "SnapshotIdentity | None": {"optional": "SnapshotIdentity"}, "MapScopePages | None": {"optional": "MapScopePages"}}
bad = []
if [p["name"] for p in o["signature"]["parameters"]] != [a for a, _ in real]: bad.append("parameter names differ")
for (n, ann), p in zip(real, o["signature"]["parameters"]):
    if not same(p["type"], PYMAP.get(ann, ann)): bad.append(f"{n}: declared {json.dumps(p['type'])} vs source {ann}")
if not same(o["signature"]["returns"], PYMAP.get(ast.unparse(q.returns), "?")): bad.append("returns differs")
row("studio", "shared-query", "query.query (explorer_queries.py)", "CURRENT", "MISMATCH" if bad else "match", "; ".join(bad) or "Path→text, `X | None`→optional; keyword-only parameters kept in order")

# TypeScript: regex on the named lines
def ts(path, pat, comp, what, note):
    t = (REPO / path).read_text(); m = re.search(pat, t)
    row("studio", comp, what, "CURRENT", "match" if m else "MISMATCH", note if m else f"pattern not found in {path}")
ts("studio/src/shell/use-design-scope.ts", r"export function useDesignScope\(workspace: Workspace\)", "studio-shell", "scope.useDesignScope", "parameter `workspace: Workspace` found; the return type is inferred in the source and cannot be compared (declared opaque DesignScope)")
ts("studio/src/design/declared-interface.ts", r"export function derivedInterfaceId\(providerId: string\): DerivedInterfaceId", "design-interface", "interface.derivedInterfaceId", "`string` → text; `DerivedInterfaceId` is a template-literal string type → text")
ts("studio/src/whiteboard/layout.ts", r"layout\(graph: ElkNode\): Promise<ElkNode>", "report-placement", "layout.layout", "`Promise<ElkNode>` → `async: true`, returns ElkNode")
ts("studio/src/studio-api.ts", r"async function request\(\s*operation: string, args: Record<string, string \| number \| null \| undefined> = \{\},\s*\): Promise<unknown>", "shell-http", "http.api_request (client side)", "`request(operation: string, args: Record<string, string|number|null|undefined>): Promise<unknown>` → operation text, args map<text, optional<text>> (values are sent with `String(value)`), async; the reply `unknown` is the JSON Row, an `Error(text)` on a non-ok reply → result<Row, text>")
t = (REPO / "src/archkeel/cli/core_explorer_http.py").read_text()
row("studio", "shell-http", "http.api_request (server side)", "CURRENT", "match" if "def _api(self, operation: str, query_string: str)" in t and "/api/v1/" in (REPO / "studio/src/studio-api.ts").read_text() else "MISMATCH",
    "`_Browse._api(operation: str, query_string: str)` (core_explorer_http.py:262) serves `GET /api/v1/{operation}`; 400 and 409 replies carry a text body. The route is not a public Python item, so the operation has no binding (SM14 reports a coverage gap)")

json.dump(rows, open(OUT + ".json", "w"), indent=1)
with open(OUT + ".md", "w") as f:
    f.write("| Tree | Component | Item | State | Result | Detail |\n|---|---|---|---|---|---|\n")
    for r in rows:
        f.write(f"| {r['tree']} | {r['component']} | `{r['item']}` | {r['state']} | {r['result']} | {r['detail']} |\n")
from collections import Counter
c = Counter((r["state"], r["result"]) for r in rows)
print(dict(c)); [print("MISMATCH", r) for r in rows if r["result"] == "MISMATCH"]
