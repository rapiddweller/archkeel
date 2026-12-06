"""The real Studio interface `fetchMapPage(parent, view, cursor, limit): Promise<MapResponse>` (studio/src/studio-api.ts:381) in Contract v6, corrected grammar.
The types come from the real TypeScript (ts_types.py). Writes examples/map-page/{valid,violations}/** and runs three readers.
usage: GRAMMAR_CHECK=<reader> python make_map_page.py <contract dir> <repo root>"""
import copy, json, os, pathlib, subprocess, sys
OUT = pathlib.Path(sys.argv[1]); REPO = pathlib.Path(sys.argv[2]); sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import semantic_check, ts_types as T
from jsonschema import Draft202012Validator
S = json.load(open(OUT / "contract.schema.json")); base = {k: v for k, v in S.items() if k != "$ref"}
V = {k: Draft202012Validator({**base, "$ref": f"#/$defs/{n}"}) for k, n in (("root", "RootNode"), ("child", "ChildNode"))}
M = "archkeel-contract-6"
L = lambda x: {"list": x}
O = lambda x: {"optional": x}
def F(n, t, **kw): return {"name": n, "type": t, **kw}
def opq(name, **kw): return {"kind": "opaque", "name": name, **kw}
MS = "studio.studio.src.studio_x2d_model_x2e_ts"

# ---- the types, from the real TypeScript ----
src = (REPO / "studio/src/studio-model.ts").read_text()
T.interface(src, "MapResponse"); T.interface(src, "StudioItem"); T.interface(src, "ScopeCounts"); T.interface(src, "StudioCoverage"); T.interface(src, "StudioEntryPoint")
T.interface(src, "DeclaredUml"); T.interface(src, "DeclaredEntity"); T.interface(src, "DeclaredRelationship")
T.interface(src, "StudioEdge", extra=[F("scope_class", "ScopeClass"), F("origin", "RelationOrigin"), F("drawn", "bool")], rename="MapEdge")   # MapEdge = StudioEdge & {...}: flattened
T.REGISTRY["ScopeClass"] = {"kind": "enumeration", "name": "ScopeClass", "values": ["internal", "boundary", "external", "untargeted"]}
T.REGISTRY["RelationOrigin"] = {"kind": "enumeration", "name": "RelationOrigin", "values": ["declared", "observed_static", "runtime_observed", "unknown"]}
T.REGISTRY["ScopeCountsByClass"] = {"kind": "record", "name": "ScopeCountsByClass", "fields": [F(k, "ScopeCounts") for k in ("internal", "boundary", "external", "untargeted")]}
# PROPOSED refinement, a SEPARATE declaration: the source type of `view` is `string` (the parameter and the field keep `text`); the four values are what the server accepts
# (explorer_map_layout.py:36). `lifecycle: planned` = not in the source types; nothing references it, so the reader reports it as a GAP (SM19).
T.REGISTRY["MapView"] = {"kind": "enumeration", "name": "MapView", "lifecycle": "planned", "values": ["components", "modules", "hierarchy", "contents"]}
mr = T.REGISTRY["MapResponse"]
for f in mr["fields"]:
    if f["name"] == "scope_counts": f["type"] = "ScopeCountsByClass"
order = ["MapResponse", "MapView", "ScopeCountsByClass", "ScopeCounts", "ScopeClass", "RelationOrigin"] + [n for n in T.REGISTRY if n not in ("MapResponse", "MapView", "ScopeCountsByClass", "ScopeCounts", "ScopeClass", "RelationOrigin")]
types = [T.REGISTRY[n] for n in order]
for t in types:
    if t["name"] in ("MapResponse", "StudioItem", "MapEdge", "DeclaredUml", "StudioCoverage", "ScopeCounts", "StudioEntryPoint"): t["binding"] = f"{MS}:{t['name'] if t['name'] != 'MapEdge' else 'MapEdge'}"
def node(id, resp, **kw): return {"schema": M, "id": id, "responsibilities": resp, **kw}
HEAD = {"id": "STUDIO-REQ", "kind": "complete_requires", "rationale": "A component uses another only where requires says so.", "provenance": ["studio/architecture.md"], "decided_by": "architect"}
root = node("studio", ["Show the system map and the design of an architecture in the browser."], scan={"language": "typescript", "roots": ["studio/src"], "namespace": "studio", "tsconfig": "studio/tsconfig.json"}, rules=[HEAD])
model = node("studio-model", ["Hold the typed records that the Studio server sends (studio/src/studio-model.ts)."], layer="foundation", types=types,
             requires=[{"component": "facts", "rationale": "Reference the one definition of TypeShape (native/facts/src/type_shape.rs).", "through": []}])
facts = node("facts", ["Define the typed facts once."], layer="foundation", types=[opq("TypeShape")])
api = node("studio-api", ["Call the Python shell over HTTP and check the reply (studio/src/studio-api.ts)."], layer="foundation",
    provides=[{"id": "map", "operations": [{
        "name": "fetchMapPage", "binding": "studio.studio.src.studio_x2d_api_x2e_ts:fetchMapPage", "async": True,
        "signature": {"parameters": [F("parent", "text"), F("view", "text"), F("cursor", O("text")), F("limit", "number")], "returns": "studio-model.MapResponse"},
        "errors": ["Error"]}]}],
    types=[{"kind": "record", "name": "Error", "fields": [F("message", "text")]}],   # the JavaScript global `Error`; the client throws it with the reply text as message (studio-api.ts:22,383)
    requires=[{"component": "studio-model", "rationale": "Name the map records that the reply carries.", "through": []}])
workspace = node("workspace", ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."], layer="foundation",
    requires=[{"component": "studio-api", "rationale": "Fetch one page of the map.", "through": ["map.fetchMapPage"], "obligation": "required"},
              {"component": "studio-model", "rationale": "Name the map records; read the counters, the cursor and the ids of a page (map-scope.ts:14-34).", "through": [], "uses": [
                  {"type": "MapResponse", "members": ["snapshot", "total", "group_total", "stub_total", "edge_total", "items", "groups", "stubs", "edges", "next_cursor", "scope_complete"]},
                  {"type": "StudioItem", "members": ["id"]}, {"type": "MapEdge", "members": ["id"]}]}])
shared = node("shared-query", ["Serve one bounded operation against a published database (src/archkeel/explorer_queries.py). The reply is `Row`; MapResponse is defined once, in studio-model."], layer="foundation",
    provides=[{"id": "query", "operations": [{"name": "query", "binding": "archkeel.explorer_queries:query", "signature": {"parameters": [
        F("path", "text"), F("root", "text"), F("operation", "text"), F("args", "Row"), F("current", O("explorer-store.SnapshotIdentity")), F("map_pages", O("MapScopePages"))], "returns": "Row"}}]}],
    types=[opq("Row", binding="archkeel.explorer_queries:Row"), opq("MapScopePages", binding="archkeel.explorer_map:MapScopePages")],
    requires=[{"component": "explorer-store", "rationale": "Name the snapshot identity.", "through": []}])
store = node("explorer-store", ["Hold the published snapshot."], layer="foundation", types=[opq("SnapshotIdentity", binding="archkeel.explorer_store:SnapshotIdentity")])
FILES = {".archkeel.json": ("root", root), "studio/src/studio-model/.archkeel.json": ("child", model), "studio/src/studio-api/.archkeel.json": ("child", api),
         "studio/src/app/.archkeel.json": ("child", workspace), "native/facts/.archkeel.json": ("child", facts), "src/archkeel/query/.archkeel.json": ("child", shared),
         "src/archkeel/store/.archkeel.json": ("child", store)}
def compact(o, indent=0, width=130):
    one = json.dumps(o, ensure_ascii=False)
    if len(one) + indent <= width or not isinstance(o, (dict, list)): return one
    pad = " " * (indent + 2)
    if isinstance(o, dict): return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {compact(v, indent + 2, width)}" for k, v in o.items()) + "\n" + " " * indent + "}"
    return "[\n" + ",\n".join(pad + compact(v, indent + 2, width) for v in o) + "\n" + " " * indent + "]"
def write(sub, files):
    for p, (_, d) in files.items():
        f = OUT / "examples/map-page" / sub / p; f.parent.mkdir(parents=True, exist_ok=True); f.write_text(compact(d) + "\n")
def readers(files, tag):
    errs = [(p, e.validator, e.message[:80]) for p, (k, d) in files.items() for e in V[k].iter_errors(d)]
    sem = semantic_check.check({p: d for p, (k, d) in files.items()})
    rust = {}
    exe = os.environ.get("GRAMMAR_CHECK")
    if exe:
        for kind in ("root", "child"):
            fs = [str(OUT / "examples/map-page" / tag / p) for p, (k, _) in files.items() if k == kind]
            if fs:
                for line in subprocess.check_output([exe, "check", kind] + fs, text=True).splitlines():
                    a, b = line.split("\t"); rust[a] = b.strip()
    return errs, sem, rust
write("valid", FILES)
errs, sem, rust = readers(FILES, "valid")
# negative cases (contract-level ones; the measured ones are the acceptance cases of MAP-PAGE.md)
def mut(id, path, fn):
    f = copy.deepcopy(FILES); fn(f[path][1]); write(f"violations/{id}", {path: f[path]}); return id, path, f
neg = [mut("MP01-uses-a-member-that-is-not-declared", "studio/src/app/.archkeel.json", lambda d: d["requires"][1]["uses"][0]["members"].append("coarse")),
       mut("MP02-rejection-written-as-a-returned-result", "studio/src/studio-api/.archkeel.json", lambda d: d["provides"][0]["operations"][0]["signature"].__setitem__("returns", {"result": ["studio-model.MapResponse", "text"]})),
       mut("MP03-omittable-is-not-a-boolean", "studio/src/studio-model/.archkeel.json", lambda d: next(t for t in d["types"] if t["name"] == "MapResponse")["fields"][-1].__setitem__("omittable", "yes")),
       mut("MP05-grant-without-through", "studio/src/app/.archkeel.json", lambda d: d["requires"][0].pop("through")),
       mut("MP04-parent-declared-as-number", "studio/src/studio-api/.archkeel.json", lambda d: d["provides"][0]["operations"][0]["signature"]["parameters"][0].__setitem__("type", "numbr"))]
negres = []
for id, path, f in neg:
    kind = f[path][0]; e = [(x.validator, x.message[:70]) for x in V[kind].iter_errors(f[path][1])]
    s = [x for x in semantic_check.check({p: d for p, (k, d) in f.items()}) if x not in sem]
    negres.append({"id": id, "structural": e[:1], "semantic_new": [list(x[:2]) for x in s]})
res = {"files": len(FILES), "schema_errors": errs, "semantic": [list(x[:2]) + [x[3]] for x in sem], "rust_reader": {k.split("valid/")[1]: v for k, v in rust.items()},
       "negative": negres, "types_declared": len(types), "fields_of_MapResponse": len(mr["fields"]),
       "opaque_or_lost": [{"context": c, "source": s_[:90], "why": w} for c, s_, w in T.LOST]}
json.dump(res, open(OUT / "examples/map-page/RESULTS.json", "w"), indent=1)
print("files", len(FILES), "| schema errors", len(errs), "| semantic", [(x[0], x[1]) for x in sem], "| rust ok", sum(v == "ok" for v in rust.values()), "of", len(rust), "| types", len(types), "| lost", len(T.LOST))
for n in negres: print(" ", n["id"], n["structural"], n["semantic_new"])
