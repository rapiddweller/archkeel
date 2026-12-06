"""Two identities. (1) the AUTHORIZATION identity = Core's contract revision digest of the `.archkeel.json` files; (2) the DOCUMENT revision = sha256 over every byte of every file
of the tree (the `.archkeel.json` files and the layout files). Which one changes when a box moves, when a file is reformatted, when the architecture changes?
usage: python layout_digest.py <contract dir>"""
import copy, hashlib, json, pathlib, sys
HERE = pathlib.Path(sys.argv[1]); sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
V = HERE / "examples/minimal/valid"
NEW = ("provides", "types", "required_interfaces", "constants", "modules")
tree = {str(p.relative_to(V)): json.load(open(p)) for p in V.rglob(".archkeel.json")}
for d in tree.values():
    d["schema"] = "archkeel-contract-5"
    for k in NEW: d.pop(k, None)
    d.setdefault("forbidden_responsibilities", [])
lay = json.load(open(V / "native/core/.archkeel.layout.json"))
LP = "native/core/.archkeel.layout.json"
text = lambda files: {k: (v if isinstance(v, str) else json.dumps(v, indent=2) + "\n") for k, v in files.items()}
def auth(files):
    d, _ = harness.run(files); res["revision_files"] = len(d["revision"]["files"]); return d["revision"]["digest"][:16]
def document(files):
    h = hashlib.sha256()
    for k in sorted(files): h.update(k.encode() + b"\0" + files[k].encode() + b"\0")
    return h.hexdigest()[:16]
def row(files):
    t = text(files); return {"authorization": auth(t), "document": document(t)}
res = {}
base = row(tree)
with_layout = row({**tree, LP: lay})
moved = copy.deepcopy(lay); moved["positions"][0]["x"] += 40
after_move = row({**tree, LP: moved})
t = text(tree); k = "native/core/.archkeel.json"; t[k] = json.dumps(json.loads(t[k])) + "\n"
reformatted = {"authorization": auth(t), "document": document(t)}
changed = copy.deepcopy(tree); changed["native/core/.archkeel.json"]["responsibilities"].append("Another duty.")
after_change = row({**tree, **{"native/core/.archkeel.json": changed["native/core/.archkeel.json"]}, LP: lay})
res.update({"tree only": base, "tree + layout file": with_layout, "box moved (layout file changed)": after_move, "one file reformatted (same content)": reformatted,
       "architecture changed (a responsibility added)": after_change})
res["authorization identity stable when a box moves"] = base["authorization"] == with_layout["authorization"] == after_move["authorization"]
res["document revision changes when a box moves"] = with_layout["document"] != after_move["document"]
res["authorization identity changes with a reformat"] = base["authorization"] != reformatted["authorization"]
json.dump(res, open(HERE / "evidence/layout-digest.json", "w"), indent=1); print(json.dumps(res, indent=1))
