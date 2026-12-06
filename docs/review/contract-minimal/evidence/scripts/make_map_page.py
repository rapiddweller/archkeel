"""First real Studio interface in Contract v6: `fetchMapPage(parent, view, cursor, limit): Promise<MapResponse>` (studio/src/studio-api.ts:381).
Writes examples/map-page/valid/** and runs the three readers on it (schema, reference model, Rust reader). The frozen grammar is NOT changed.
usage: GRAMMAR_CHECK=<reader> python make_map_page.py <contract dir>"""
import json, os, pathlib, subprocess, sys
OUT = pathlib.Path(sys.argv[1]); sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import semantic_check
from jsonschema import Draft202012Validator
S = json.load(open(OUT / "contract.schema.json")); base = {k: v for k, v in S.items() if k != "$ref"}
V = {k: Draft202012Validator({**base, "$ref": f"#/$defs/{n}"}) for k, n in (("root", "RootNode"), ("child", "ChildNode"))}
M = "archkeel-contract-6"
L = lambda x: {"list": x}
O = lambda x: {"optional": x}
R = lambda a, b: {"result": [a, b]}
def F(n, t): return {"name": n, "type": t}
def rec(name, *fields, **kw): return {"kind": "record", "name": name, "fields": [F(*f) for f in fields], **kw}
def enum(name, *vals, **kw): return {"kind": "enumeration", "name": name, "values": list(vals), **kw}
def opq(name, **kw): return {"kind": "opaque", "name": name, **kw}
MS = "studio.studio.src.studio_x2d_model_x2e_ts"

types = [
    # studio/src/studio-model.ts:120-141 (MapResponse), 143-: the types it uses. `Optional` below = the contract's only nullable/absent form: see MAP-PAGE.md
    rec("MapResponse", ("snapshot", "text"), ("parent", "text"), ("view", "MapView"), ("items", L("StudioItem")), ("groups", L("StudioItem")), ("scope_chain", L("StudioItem")),
        ("stubs", L("StudioItem")), ("edges", L("MapEdge")), ("scope_counts", "ScopeCountsByClass"), ("next_cursor", O("text")), ("total", O("integer")),
        ("group_total", "integer"), ("stub_total", "integer"), ("edge_total", "integer"), ("scope_complete", "bool"), ("coverage", O("StudioCoverage")),
        ("module_overview", O("bool")), ("module_total", O("integer")), ("scope_truncated", O("bool")), ("declared_uml", O("DeclaredUml")), binding=MS + ":MapResponse"),
    enum("MapView", "components", "modules", "hierarchy", "contents"),
    rec("ScopeCounts", ("drawn", "integer"), ("underlying", "integer"), ("not_drawn", "integer"), binding=MS + ":ScopeCounts"),
    rec("ScopeCountsByClass", ("internal", "ScopeCounts"), ("boundary", "ScopeCounts"), ("external", "ScopeCounts"), ("untargeted", "ScopeCounts")),
    rec("StudioCoverage", ("parts", O(L("CoveragePart"))), ("total", O({"map": ["text", "integer"]})), ("observed_only", O("bool")), ("truncated", O("bool")),
        ("complete", O("bool")), ("external_imports", O("ExternalImports")), binding=MS + ":StudioCoverage"),
    rec("CoveragePart", ("part", O("text")), ("language", O("text")), ("files_indexed", O("integer")), ("files_with_symbols", O("integer")), ("facts", O("CoverageFacts")),
        ("files_with_calls", O("integer")), ("entry_points", O("EntryPoints"))),
    rec("CoverageFacts", ("calls", O("integer"))),
    rec("EntryPoints", ("entries", L("StudioEntryPoint")), ("unread", L("text"))),
    rec("StudioEntryPoint", ("kind", "text"), ("basis", "EntryBasis"), ("name", "text"), ("target", O("text")), ("evidence", "EntryEvidence"), binding=MS + ":StudioEntryPoint"),
    enum("EntryBasis", "declared", "observed"),
    rec("EntryEvidence", ("path", "text"), ("key", O("text"))),
    rec("ExternalImports", ("total", "integer"), ("packages", L("text"))),
    # passed through by the consumer (map-scope.ts only pushes and counts them): the fields are read by other consumers (renderers), not declared here
    opq("StudioItem", binding=MS + ":StudioItem"), opq("MapEdge", binding=MS + ":MapEdge"), opq("DeclaredUml", binding=MS + ":DeclaredUml"),
]
def node(id, resp, **kw): return {"schema": M, "id": id, "responsibilities": resp, **kw}
HEAD = {"id": "STUDIO-REQ", "kind": "complete_requires", "rationale": "A component uses another only where requires says so.", "provenance": ["studio/architecture.md"], "decided_by": "architect"}
root = node("studio", ["Show the system map and the design of an architecture in the browser."], scan={"language": "typescript", "roots": ["studio/src"], "namespace": "studio", "tsconfig": "studio/tsconfig.json"}, rules=[HEAD])
model = node("studio-model", ["Hold the typed records that the Studio server sends (studio/src/studio-model.ts)."], layer="foundation", types=types)
api = node("studio-api", ["Call the Python shell over HTTP and check the reply (studio/src/studio-api.ts)."], layer="foundation",
    provides=[{"id": "map", "operations": [{
        "name": "fetchMapPage", "binding": "studio.studio.src.studio_x2d_api_x2e_ts:fetchMapPage", "async": True,
        "signature": {"parameters": [F("parent", "text"), F("view", "studio-model.MapView"), F("cursor", O("text")), F("limit", "integer")],
                      "returns": R("studio-model.MapResponse", "text")}}]}],
    requires=[{"component": "studio-model", "rationale": "Name the map records that the reply carries."}])
workspace = node("workspace", ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."], layer="foundation",
    requires=[{"component": "studio-api", "rationale": "Fetch one page of the map.", "through": ["map.fetchMapPage"]},
              {"component": "studio-model", "rationale": "Name the map records; read the counters and the cursor of a page.", "through": [], "uses": [
                  {"type": "MapResponse", "members": ["snapshot", "total", "group_total", "stub_total", "edge_total", "items", "groups", "stubs", "edges", "next_cursor", "scope_complete"]}]}],
    required_interfaces=[{"provider": "studio-api", "interface": "map", "operations": ["fetchMapPage"], "rationale": "The scope loader fetches pages of 200 until the cursor is null."}])
# the Python producer's own typed reply part (src/archkeel/explorer_map_nodes.py:_MapLayout)
shared = node("shared-query", ["Serve one bounded operation against a published database (src/archkeel/explorer_queries.py)."], layer="foundation", types=[
    rec("MapLayout", ("parent", "text"), ("view", "text"), ("module_overview", "bool"), ("module_total", O("integer")), ("items", L("MapNode")), ("groups", L("MapNode")), ("total", "integer"),
        ("coarse", O("bool")), ("scope_truncated", O("bool")), binding="archkeel.explorer_map_nodes:MapLayout"), opq("MapNode", binding="archkeel.explorer_map_nodes:MapNode")])
FILES = {".archkeel.json": ("root", root), "studio/src/studio-model/.archkeel.json": ("child", model), "studio/src/studio-api/.archkeel.json": ("child", api),
         "studio/src/app/.archkeel.json": ("child", workspace), "src/archkeel/query/.archkeel.json": ("child", shared)}
def compact(o, indent=0, width=130):
    one = json.dumps(o, ensure_ascii=False)
    if len(one) + indent <= width or not isinstance(o, (dict, list)): return one
    pad = " " * (indent + 2)
    if isinstance(o, dict): return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {compact(v, indent + 2, width)}" for k, v in o.items()) + "\n" + " " * indent + "}"
    return "[\n" + ",\n".join(pad + compact(v, indent + 2, width) for v in o) + "\n" + " " * indent + "]"
for p, (_, d) in FILES.items():
    f = OUT / "examples/map-page/valid" / p; f.parent.mkdir(parents=True, exist_ok=True); f.write_text(compact(d) + "\n")
errs = [(p, e.message[:90]) for p, (k, d) in FILES.items() for e in V[k].iter_errors(d)]
sem = semantic_check.check({p: d for p, (k, d) in FILES.items()})
exe = os.environ.get("GRAMMAR_CHECK"); rust = {}
if exe:
    for kind in ("root", "child"):
        fs = [str(OUT / "examples/map-page/valid" / p) for p, (k, _) in FILES.items() if k == kind]
        for line in subprocess.check_output([exe, "check", kind] + fs, text=True).splitlines():
            a, b = line.split("\t"); rust[a] = b
res = {"files": len(FILES), "schema_errors": errs, "semantic": [list(x[:2]) + [x[3]] for x in sem], "rust_reader": {k.split("map-page/valid/")[1]: v for k, v in rust.items()},
       "bytes": {p: (OUT / "examples/map-page/valid" / p).stat().st_size for p in FILES}}
json.dump(res, open(OUT / "examples/map-page/RESULTS.json", "w"), indent=1)
print("files", len(FILES), "| schema errors", len(errs), "| semantic", [(x[0], x[1]) for x in sem], "| rust reader ok", sum(v == "ok" for v in rust.values()), "of", len(rust))
