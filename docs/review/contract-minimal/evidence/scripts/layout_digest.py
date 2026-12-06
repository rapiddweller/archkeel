"""Identities. (1) Core's `revision.digest` today (raw bytes of the `.archkeel.json` files; evidence). (2) The proposed AUTHORIZATION identity (reference definition below):
sha256 over the sorted pairs (relative directory of a node, canonical content of the node). It includes the content, the relative file path and so the directory ownership
(which directory holds which node); layout files and formatting are outside. (3) The DOCUMENT revision: sha256 over every byte of every file of the tree, layout files included.
usage: python layout_digest.py <contract dir>"""
import copy, hashlib, json, pathlib, sys
HERE = pathlib.Path(sys.argv[1]); sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
V = HERE / "examples/minimal/valid"
LP = "native/core/.archkeel.layout.json"
full = {str(p.relative_to(V)): json.load(open(p)) for p in V.rglob("*.json")}
nodes = {k: v for k, v in full.items() if k.endswith("/.archkeel.json") or k == ".archkeel.json"}
lay = full[LP]
NEW = ("provides", "types", "required_interfaces", "constants", "modules", "lifecycle")
def today(tree):
    t = copy.deepcopy(tree)
    for d in t.values():
        d["schema"] = "archkeel-contract-5"
        for k in NEW: d.pop(k, None)
        d.setdefault("forbidden_responsibilities", [])
        for r in d.get("requires", []):
            for k in ("modules", "uses", "obligation", "lifecycle"): r.pop(k, None)
    return t
def text(files): return {k: (v if isinstance(v, str) else json.dumps(v, indent=2) + "\n") for k, v in files.items()}
def core_digest(files):
    d, _ = harness.run(today({k: v for k, v in files.items() if not isinstance(v, str) and k.endswith(".archkeel.json")})); return d["revision"]["digest"][:16]
def authorization(files):
    h = hashlib.sha256()
    for path in sorted(k for k in files if k == ".archkeel.json" or k.endswith("/.archkeel.json")):
        doc = files[path] if not isinstance(files[path], str) else json.loads(files[path])
        h.update(path.rsplit("/.archkeel.json", 1)[0].encode() if "/" in path else b"."); h.update(b"\0")
        h.update(json.dumps(doc, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()); h.update(b"\0")
    return h.hexdigest()[:16]
def document(files):
    t = text(files); h = hashlib.sha256()
    for k in sorted(t): h.update(k.encode() + b"\0" + t[k].encode() + b"\0")
    return h.hexdigest()[:16]
def row(files): return {"core_digest_today": core_digest(files), "authorization": authorization(files), "document": document(files)}
def with_layout(n, l=lay): return {**n, LP: l}
base = row(nodes)
res = {"tree only": base, "tree + layout file": row(with_layout(nodes))}
moved = copy.deepcopy(lay); moved["positions"][0]["x"] += 40
res["box moved (layout file changed)"] = row(with_layout(nodes, moved))
re_fmt = copy.deepcopy(nodes); k = "native/core/.archkeel.json"; re_fmt[k] = json.dumps(nodes[k]) + "\n"
res["one node file reformatted (same content)"] = row(with_layout(re_fmt))
chg = copy.deepcopy(nodes); chg[k]["responsibilities"].append("Another duty."); res["architecture changed (a responsibility added)"] = row(with_layout(chg))
ren = {("native/evaluation/.archkeel.json" if p == "native/eval/.archkeel.json" else p): v for p, v in nodes.items()}; res["folder renamed (native/eval -> native/evaluation, same content)"] = row(with_layout(ren))
mv = {("native/eval/inner/.archkeel.json" if p == "native/eval/.archkeel.json" else p): v for p, v in nodes.items()}; res["node moved into a sub-folder (same content)"] = row(with_layout(mv))
sw = copy.deepcopy(nodes); sw["native/model/.archkeel.json"], sw["native/facts/.archkeel.json"] = nodes["native/facts/.archkeel.json"], nodes["native/model/.archkeel.json"]; res["two nodes swap directories (same content, other owners)"] = row(with_layout(sw))
b = res["tree only"]["authorization"]
res["checks"] = {
 "authorization stable: layout file added": res["tree + layout file"]["authorization"] == b,
 "authorization stable: box moved": res["box moved (layout file changed)"]["authorization"] == b,
 "authorization stable: reformat": res["one node file reformatted (same content)"]["authorization"] == b,
 "authorization changes: content": res["architecture changed (a responsibility added)"]["authorization"] != b,
 "authorization changes: folder renamed": res["folder renamed (native/eval -> native/evaluation, same content)"]["authorization"] != b,
 "authorization changes: node moved": res["node moved into a sub-folder (same content)"]["authorization"] != b,
 "authorization changes: two nodes swap directories": res["two nodes swap directories (same content, other owners)"]["authorization"] != b,
 "document revision changes: box moved": res["box moved (layout file changed)"]["document"] != res["tree + layout file"]["document"],
 "today's Core digest changes: reformat (it is a document revision of the node files)": res["one node file reformatted (same content)"]["core_digest_today"] != base["core_digest_today"],
 "today's Core digest stable: box moved": res["box moved (layout file changed)"]["core_digest_today"] == base["core_digest_today"]}
json.dump(res, open(HERE / "evidence/layout-digest.json", "w"), indent=1); print(json.dumps(res["checks"], indent=1))
