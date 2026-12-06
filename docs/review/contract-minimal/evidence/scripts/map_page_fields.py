"""Field by field: the real TypeScript declaration, the real Python reply line, the state on each side, and the contract form of examples/map-page. Quotes are read from the source files.
usage: python map_page_fields.py <repo root> <contract dir>"""
import json, pathlib, re, sys
REPO = pathlib.Path(sys.argv[1]); D = pathlib.Path(sys.argv[2])
def lines(p): return (REPO / p).read_text().splitlines()
def find(path, needle, after=0):
    for i, l in enumerate(lines(path), 1):
        if i > after and needle in l: return i, l.strip()
    raise SystemExit(f"not found: {needle} in {path}")
TS = "studio/src/studio-model.ts"; ts = lines(TS)
start = next(i for i, l in enumerate(ts) if l.startswith("export interface MapResponse")); fields = []
for i in range(start + 1, len(ts)):
    if ts[i].startswith("}"): break
    m = re.match(r"\s+(\w+)(\?)?: (.+);$", ts[i]); fields.append((m.group(1), bool(m.group(2)), m.group(3), i + 1, ts[i].strip()))
Q, ML, MP, MH, MN = "src/archkeel/explorer_queries.py", "src/archkeel/explorer_map_layout.py", "src/archkeel/explorer_map.py", "src/archkeel/explorer_hierarchy.py", "src/archkeel/explorer_map_nodes.py"
py = {  # field -> (file, needle, state on the Python side)
 "snapshot": (Q, '"snapshot": path.stem', "always set"), "coverage": (Q, '"coverage": json.loads(coverage) if coverage else None', "always set; an object or None"),
 "parent": (ML, '"parent": parent', "always set"), "view": (ML, '"view": view', "always set"), "module_overview": (ML, '"module_overview": overview', "always set (both layout paths)"),
 "module_total": (ML, '"module_total": module_total', "always set; int or None"), "total": (ML, '"total": len(items)', "always set; None for a target in the modules and hierarchy views (explorer_map.py:344)"),
 "items": (MP, '"items": layout["items"][offset:end]', "always set"), "groups": (MP, '"groups": layout["groups"][offset:end]', "always set"), "stubs": (MP, '"stubs": stubs[offset:end]', "always set"),
 "edges": (MP, '"edges": edges[offset:end]', "always set"), "group_total": (MP, '"group_total": len(layout["groups"])', "always set"), "stub_total": (MP, '"stub_total": len(stubs)', "always set"),
 "edge_total": (MP, '"edge_total": len(edges)', "always set"), "scope_counts": (MP, '"scope_counts": counts', "always set"), "scope_chain": (MP, '"scope_chain": _scope_chain(db, parent)', "always set"),
 "next_cursor": (MP, '"next_cursor": None if complete', "always set; None on the last page"), "scope_complete": (MP, '"scope_complete": complete', "always set"),
 "scope_truncated": (MH, '"scope_truncated": False', "set only on the module-hierarchy path (`NotRequired` in `_MapLayout`)"),
 "declared_uml": (Q, 'scene["declared_uml"] = json.loads(', "set only for a target snapshot that has the table")}
def tsstate(opt, ty):
    null = "| null" in ty
    return {(False, False): "required", (False, True): "required, nullable", (True, False): "omittable", (True, True): "omittable, nullable"}[(opt, null)]
rows = []; collapsed = []
for n, opt, ty, ln, src in fields:
    f, needle, state = py[n]; pl, pt = find(f, needle)
    contract = "optional<…>" if ("| null" in ty or opt) else "plain type"
    s = tsstate(opt, ty)
    if contract == "optional<…>": collapsed.append((n, s))
    esc = lambda x: x.replace("|", "\\|")
    rows.append(f"| `{n}` | `{TS}:{ln}` `{esc(src)}` | `{f}:{pl}` `{pt}` | {s} | {state} | {contract} |")
out = "| Field | Real TypeScript declaration | Real Python reply | TS state | Python state | Contract form |\n|---|---|---|---|---|---|\n" + "\n".join(rows)
# the Python typed reply part: `_MapLayout`
cl, _ = find(MN, "class _MapLayout(TypedDict)")
py_rows = [("module_total", "required, nullable", "int | None"), ("coarse", "omittable", "NotRequired[bool]"), ("scope_truncated", "omittable", "NotRequired[bool]")]
out += f"\n\nPython's own typed reply part, `{MN}:{cl}` `class _MapLayout(TypedDict)`: " + "; ".join(f"`{n}` {s} (`{t}`)" for n, s, t in py_rows) + ".\n"
states = sorted({s for _, s in collapsed}); joined = "; ".join(states)
out += f"\nFields written as `optional<…>` in the contract: {len(collapsed)} of {len(fields)}; they carry {len(states)} different states ({joined}).\n"
open(D / "evidence/map-page-fields.md", "w").write(out + "\n"); print(out[-600:])
json.dump({"fields": len(fields), "optional_form": len(collapsed), "states": states}, open(D / "evidence/map-page-fields.json", "w"))

# signature of the operation against the real declaration
sig = (REPO / "studio/src/studio-api.ts").read_text()
m = re.search(r"export async function fetchMapPage\(parent: string, view: string, cursor: string \| null, limit: number\): Promise<MapResponse>", sig)
ex = json.load(open(D / "examples/map-page/valid/studio/src/studio-api/.archkeel.json"))["provides"][0]["operations"][0]
rows = [("parent", "string", "text", "exact"), ("view", "string", "MapView (enumeration of 4 values, `explorer_map_layout.py:36`)", "GAP: the source type is `string`; the closed set is a refinement that no source type states"),
        ("cursor", "string | null", "optional<text>", "exact (required parameter, may be null)"), ("limit", "number", "integer", "exact"),
        ("returns", "Promise<MapResponse>", "async + result<MapResponse, text>", "GAP: the value part and `async` match; the error element is not in the source type (the client throws `Error(text)`, `studio-api.ts:22,383`)")]
out2 = f"\n\nSignature found in source: {'yes' if m else 'NO'} (`studio/src/studio-api.ts:381`). Declared: `async={ex.get('async')}`, parameters {[p['name'] for p in ex['signature']['parameters']]}.\n\n| Item | Source | Contract | Comparison |\n|---|---|---|---|\n" + "\n".join(f"| {a} | `{b.replace("|", chr(92) + "|")}` | {c} | {d} |" for a, b, c, d in rows) + "\n"
open(D / "evidence/map-page-fields.md", "a").write(out2); print(out2[:300])
