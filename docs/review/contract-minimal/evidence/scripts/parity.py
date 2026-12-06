"""Parity of the proposed reader and schema against TODAY's parser (prebuilt Core, operation contract_v2) on one corpus.
Each case mutates ONE field of a small valid tree that uses only fields that exist in both grammars. For Core the tree is translated
to marker 5 (add forbidden_responsibilities and rule head fields). A difference is listed with a reason or marked UNEXPLAINED.
usage: python3 parity.py <contract dir> <core binary>      env GRAMMAR_CHECK = reader binary"""
import copy, json, os, pathlib, shutil, subprocess, sys, tempfile
OUT = pathlib.Path(sys.argv[1]); CORE = sys.argv[2]
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from jsonschema import Draft202012Validator
SCHEMA = json.load(open(OUT / "contract.schema.json")); base = {k: v for k, v in SCHEMA.items() if k != "$ref"}
V = {"root": Draft202012Validator({**base, "$ref": "#/$defs/RootNode"}), "child": Draft202012Validator({**base, "$ref": "#/$defs/ChildNode"})}
N6 = "archkeel-contract-6"
ROOT = {"schema": N6, "id": "archkeel", "responsibilities": ["Check."], "scan": {"language": "rust", "roots": ["native"], "namespace": "native"},
        "rules": [{"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.", "provenance": ["README.md"], "decided_by": "architect"}]}
EVAL = {"schema": N6, "id": "eval", "responsibilities": ["Decide."], "requires": [{"component": "model", "rationale": "Read the model.", "through": ["a.b"]}]}
MODEL = {"schema": N6, "id": "model", "responsibilities": ["Model."]}
FILES = {".archkeel.json": ("root", ROOT), "native/eval/.archkeel.json": ("child", EVAL), "native/model/.archkeel.json": ("child", MODEL)}
R_, E_ = ".archkeel.json", "native/eval/.archkeel.json"


def to_today(files):
    out = copy.deepcopy(files)
    for _, d in out.values():
        d["schema"] = "archkeel-contract-5"
        d.setdefault("forbidden_responsibilities", [])
    return out


def core(files):
    d = pathlib.Path(tempfile.mkdtemp(prefix="par-")).resolve()
    try:
        for rel, doc in files.items():
            p = d / rel; p.parent.mkdir(parents=True, exist_ok=True); p.write_text(json.dumps(doc) + "\n")
        (d / "archkeel.toml").write_text('[scan]\nroot = "."\nlanguage = "python"\nroots = ["."]\nnamespace = "x"\n')
        subprocess.run("git init -q . && git add -A && git -c user.email=a@b -c user.name=x commit -qm i", shell=True, cwd=d, check=True)
        req = json.dumps({"protocol": "archkeel-core-scan-2", "mode": "contract_v2", "root": str(d), "config": "archkeel.toml", "discover_root": False})
        r = json.loads(subprocess.run([CORE, "scan"], input=req.encode(), capture_output=True).stdout.decode().splitlines()[-1])
        return r["outcome"] == "completed"
    finally:
        shutil.rmtree(d, ignore_errors=True)


def reader(files):
    exe = os.environ["GRAMMAR_CHECK"]; ok = True; tmp = pathlib.Path(tempfile.mkdtemp(prefix="rd-"))
    try:
        for rel, (kind, doc) in files.items():
            f = tmp / rel.replace("/", "_"); f.write_text(json.dumps(doc))
            if subprocess.check_output([exe, "check", kind, str(f)], text=True).split("\t")[1].strip() != "ok":
                ok = False
        return ok
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def schema(files):
    return all(not list(V[k].iter_errors(d)) for k, d in files.values())


def case(label, path, fn, note=""):
    return (label, path, fn, note)


def setk(*keys):
    def f(v):
        def g(d):
            x = d
            for k in keys[:-1]:
                x = x[k]
            x[keys[-1]] = v
        return g
    return f


C = []
for v in ["eval", "Eval", "my dir", "", "-x", "ev al", "a_b-1", "eval\n", "é"]:
    C.append(case(f"id = {v!r}", E_, setk("id")(v)))
for v in [[], ["a"], ["a", "a"], [" "], ["\u001c"], [""], ["a b", " a b"], ["\ufeff"], ["\u0085"], ["\u00a0"], ["\u3000"]]:
    C.append(case(f"responsibilities = {v!r}", E_, setk("responsibilities")(v)))
C.append(case("forbidden_responsibilities absent", E_, lambda d: None, "today requires the key; the proposal makes it optional (breaking, marker 6)"))
for v in [["a.b"], ["a.b", "a.b"], [""], [" "], []]:
    C.append(case(f"requires[0].through = {v!r}", E_, lambda d, v=v: d["requires"][0].__setitem__("through", v),
                  "today `through` is free text; the proposal needs `interface.operation`" if v == [""] or v == [" "] else ""))
C.append(case("requires[0].through = ['a']", E_, lambda d: d["requires"][0].__setitem__("through", ["a"]), "today free text; the proposal needs interface.operation (SM3)"))
for v in ["  ", ""]:
    C.append(case(f"requires[0].rationale = {v!r}", E_, lambda d, v=v: d["requires"][0].__setitem__("rationale", v)))
C.append(case("requires[0].through absent", E_, lambda d: d["requires"][0].pop("through"), "today an absent `through` means every operation (flat: every port); the proposal refuses it: a provider that gains an operation must not widen a grant"))
C.append(case("requires: two grants for one provider", E_, lambda d: d["requires"].append(dict(d["requires"][0])), "structural in neither; SM2 in the semantic test"))
C.append(case("requires[0].component = ''", E_, lambda d: d["requires"][0].__setitem__("component", "")))
for v in [["native"], ["native/"], ["a//b"], ["./native"], ["native/./x"], ["my dir"], ["café"], ["."], [".."], ["a..b"], ["/etc"], ["a\\b"], ["a:b"], [], ["a", "a"], [""]]:
    C.append(case(f"scan.roots = {v!r}", R_, lambda d, v=v: d["scan"].__setitem__("roots", v)))
for v in ["rust", "go", " ", ""]:
    C.append(case(f"scan.language = {v!r}", R_, lambda d, v=v: d["scan"].__setitem__("language", v)))
for v in ["", " ", "x"]:
    C.append(case(f"scan.namespace = {v!r}", R_, lambda d, v=v: d["scan"].__setitem__("namespace", v)))
for v in ["tsconfig.json", "../x", "."]:
    C.append(case(f"scan.tsconfig = {v!r}", R_, lambda d, v=v: d["scan"].__setitem__("tsconfig", v)))
for v in ["REQ", "REQ-COMPLETE", "req", "", " "]:
    C.append(case(f"rules[0].id = {v!r}", R_, lambda d, v=v: d["rules"][0].__setitem__("id", v)))
C.append(case("rules[0].rationale = ' '", R_, lambda d: d["rules"][0].__setitem__("rationale", " ")))
C.append(case("rules = []", R_, setk("rules")([])))
C.append(case("rules[0] with an unknown field", R_, lambda d: d["rules"][0].__setitem__("zz", 1)))
C.append(case("rules[0] kind unused_public (needs source)", R_, lambda d: d["rules"].append({"id": "U", "kind": "unused_public", "rationale": "x", "provenance": ["a"], "decided_by": "architect", "source": {"include": ["a"], "exclude": []}})))
C.append(case("rules[0] kind file_size without source", R_, lambda d: d["rules"].append({"id": "F", "kind": "file_size", "rationale": "x", "provenance": ["a"], "decided_by": "architect", "max_lines": 5})))
C.append(case("rules[0] kind no_such_kind", R_, lambda d: d["rules"].append({"id": "K", "kind": "no_such_kind", "rationale": "x", "provenance": ["a"], "decided_by": "architect"})))
for v in ["evaluation", "", " "]:
    C.append(case(f"layer = {v!r}", E_, lambda d, v=v: d.__setitem__("layer", v)))
for v in ["architect", "agent", "intern", ""]:
    C.append(case(f"decided_by = {v!r}", E_, lambda d, v=v: d.__setitem__("decided_by", v)))
for v in [["a.b:C"], ["a.b"], ["a b"], ["a.b", "a.b"], []]:
    C.append(case(f"planned = {v!r}", E_, lambda d, v=v: d.__setitem__("planned", v)))
C.append(case("requires[0].decided_by = 'intern'", E_, lambda d: d["requires"][0].__setitem__("decided_by", "intern")))
C.append(case("rules[0] file_size max_lines = 'x' (typed)", R_, lambda d: d["rules"].append({"id": "F", "kind": "file_size", "rationale": "x", "provenance": ["a"], "decided_by": "architect", "source": {"include": ["a"], "exclude": []}, "max_lines": "x"})))
C.append(case("rules[0] file_size max_lines = 0 (typed)", R_, lambda d: d["rules"].append({"id": "F", "kind": "file_size", "rationale": "x", "provenance": ["a"], "decided_by": "architect", "source": {"include": ["a"], "exclude": []}, "max_lines": 0})))
C.append(case("rules[0] without provenance", R_, lambda d: d["rules"][0].pop("provenance")))
C.append(case("rules[0] provenance = []", R_, lambda d: d["rules"][0].__setitem__("provenance", [])))
C.append(case("rules[0] decided_by absent", R_, lambda d: d["rules"][0].pop("decided_by")))
C.append(case("declarations = {premises: []}", R_, lambda d: d.__setitem__("declarations", {"premises": []})))
C.append(case("declarations = {premises: 'x'}", R_, lambda d: d.__setitem__("declarations", {"premises": "x"})))
C.append(case("declarations with an unknown key", R_, lambda d: d.__setitem__("declarations", {"zz": []})))
C.append(case("declarations = null", R_, lambda d: d.__setitem__("declarations", None), "today reads null as absent (presence tracking); the proposal: leave the key out"))
C.append(case("rules = null", R_, lambda d: d.__setitem__("rules", None), "today reads null as absent (presence tracking); the proposal: leave the key out"))
C.append(case("layer = null", E_, lambda d: d.__setitem__("layer", None), "today reads null as absent (presence tracking); the proposal: leave the key out"))
C.append(case("unknown key `zz` in a node", E_, setk("zz")(1)))
C.append(case("`rules` in a child", E_, setk("rules")([]) , ""))
C.append(case("`scan` in a child", E_, setk("scan")({"language": "rust", "roots": ["x"], "namespace": "x"}), "today accepts `scan` in a child (battery S18); the proposal: root only"))
C.append(case("marker archkeel-contract-6 vs 5", E_, lambda d: None, "marker bump (breaking)"))

DELIBERATE = {  # label -> reason
 "forbidden_responsibilities absent": "required today; optional in the proposal (marker 6)",
 "`scan` in a child": "root only in the proposal (the measuring area is one per repository)",
 "requires[0].through = ['a']": "today free text; the proposal needs interface.operation",
 "requires[0].through = ['']": "today accepts? (see row); proposal needs interface.operation",
 "requires[0].through = [' ']": "today accepts? (see row); proposal needs interface.operation",
}
rows = []
for label, path, fn, note in C:
    files = copy.deepcopy(FILES)
    fn(files[path][1])
    if label == "marker archkeel-contract-6 vs 5":
        c = core({k: v for k, (kd, v) in to_today(files).items()})  # translated: marker 5 accepted
        t = core({k: v for k, (kd, v) in files.items()})  # marker 6 sent to today's Core
        rows.append({"case": label, "today": f"{c} (marker 5) / {t} (marker 6)", "schema": schema(files), "reader": reader(files), "equal": None, "reason": note})
        continue
    t = core({k: v for k, (kd, v) in to_today(files).items()})
    s = schema(files); r = reader(files)
    eq = (t == s == r)
    reason = ""
    if not eq:
        reason = note or DELIBERATE.get(label, "") or ("the `planned` list is replaced by `lifecycle: planned` on the declaration itself (one declaration, one state)" if label.startswith("planned =") else "")
        if not reason:
            reason = "UNEXPLAINED"
    rows.append({"case": label, "today": t, "schema": s, "reader": r, "equal": eq, "reason": reason})
json.dump(rows, open(OUT / "evidence/parity.json", "w"), indent=1)
diff = [x for x in rows if x["equal"] is False]
print("cases", len(rows), "equal", sum(1 for x in rows if x["equal"]), "differ", len(diff), "UNEXPLAINED", sum(1 for x in diff if x["reason"] == "UNEXPLAINED"))
for x in diff:
    print(f"  {x['case']:55} today={x['today']!s:5} schema={x['schema']!s:5} reader={x['reader']!s:5} {x['reason']}")

# ---- extra parity: real rule ids of the four flat contracts, and every rule kind of the catalog ----
repo = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
extra = {}
if repo:
    ids = []
    for f in ["native/architecture-contract.json", "studio/architecture-contract.json", "docs/architecture/target/shell-contract.json", "docs/architecture/target/browser-contract.json"]:
        ids += [r["id"] for r in json.load(open(repo / f))["rules"]]
    ok_s = ok_r = 0
    for rid in ids:
        files = copy.deepcopy(FILES); files[R_][1]["rules"][0]["id"] = rid
        ok_s += schema(files); ok_r += reader(files)
    extra["flat_rule_ids"] = {"count": len(ids), "schema_accepts": ok_s, "reader_accepts": ok_r}
    ok_s = ok_r = n = 0
    for f in ["native/architecture-contract.json", "studio/architecture-contract.json", "docs/architecture/target/shell-contract.json", "docs/architecture/target/browser-contract.json"]:
        rules = json.load(open(repo / f))["rules"]
        files = copy.deepcopy(FILES); files[R_][1]["rules"] = rules
        n += len(rules); ok_s += len(rules) * schema(files); ok_r += len(rules) * reader(files)
    extra["real_rules_typed"] = {"count": n, "schema_accepts_all_of_each_file": ok_s, "reader_accepts_all_of_each_file": ok_r}
extra["schema_vs_reader_disagreements"] = sum(1 for x in rows if x["equal"] is not None and x["schema"] != x["reader"])
json.dump(extra, open(OUT / "evidence/parity-extra.json", "w"), indent=1); print("extra:", extra)
