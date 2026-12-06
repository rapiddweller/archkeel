"""Compatibility of the corrected grammar with the frozen one. Takes the valid example files of the FROZEN commit (git), removes the one key that the correction removes
(`required_interfaces`), and reads them with the NEW schema and the NEW Rust reader. `omittable`, `lifecycle` and `obligation` are additive; the removal of the need list and the required `through` are the breaking parts.
usage: GRAMMAR_CHECK=<reader> python compat_check.py <repo dir> <frozen commit> <contract dir>"""
import json, os, pathlib, subprocess, sys, tempfile
from jsonschema import Draft202012Validator
REPO, COMMIT, D = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
S = json.load(open(D / "contract.schema.json")); base = {k: v for k, v in S.items() if k != "$ref"}
V = {k: Draft202012Validator({**base, "$ref": f"#/$defs/{n}"}) for k, n in (("root", "RootNode"), ("child", "ChildNode"), ("layout", "LayoutFile"))}
rel = "docs/review/contract-minimal/examples/"
names = subprocess.check_output(["git", "-C", REPO, "ls-tree", "-r", "--name-only", COMMIT, rel], text=True).split()
files = [n for n in names if "/valid/" in n and n.endswith(".json")]
tmp = pathlib.Path(tempfile.mkdtemp()); ok_s = ok_r = needs = 0; res = {}
strict_s = nothrough = 0
for n in files:
    d = json.loads(subprocess.check_output(["git", "-C", REPO, "show", f"{COMMIT}:{n}"], text=True))
    if "required_interfaces" in d: needs += 1; d.pop("required_interfaces")
    base_name = n.rsplit("/", 1)[1]
    missing = [g for g in d.get("requires", []) if "through" not in g]; nothrough += bool(missing)
    kind = "layout" if base_name.endswith("layout.json") else ("root" if n.endswith("/valid/.archkeel.json") else "child")
    strict_s += not list(V[kind].iter_errors(d))                       # as the frozen file is, minus the need list
    for g in missing: g["through"] = []                                # the mechanical edit: an explicit (here type-only) operation list
    ok_s += not list(V[kind].iter_errors(d))
    f = tmp / (str(len(res)) + ".json"); f.write_text(json.dumps(d)); res[str(f)] = kind
for kind in ("root", "child", "layout"):
    fs = [f for f, k in res.items() if k == kind]
    if fs: ok_r += sum(l.split("\t")[1].strip() == "ok" for l in subprocess.check_output([os.environ["GRAMMAR_CHECK"], "check", kind] + fs, text=True).splitlines())
out = {"frozen_commit": COMMIT, "valid_files": len(files), "files_with_required_interfaces_removed": needs, "files_with_a_grant_without_through": nothrough, "schema_accepts_after_removing_needs_only": strict_s, "schema_accepts_after_removing_needs_and_adding_explicit_through": ok_s, "reader_accepts_after_both_edits": ok_r, "note": "an absent through meant every operation; the edit [] is NOT equivalent: each grant needs a human decision on its operation list"}
json.dump(out, open(D / "evidence/compat-check.json", "w"), indent=1); print(out)
