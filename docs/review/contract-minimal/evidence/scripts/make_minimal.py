"""Generate the minimal Core-to-Eval contract (root, eval, core, report + owners of the exchanged types), then run TWO separate tests:
  1. structural: jsonschema (Draft 2020-12) against contract.schema.json, one node at a time
  2. semantic: scripts/semantic_check.py over the whole tree (only for trees that pass test 1)
Every violation is a replacement of one or more node files of the valid tree. The manifest names the test and the expected cause.
usage: python3 make_minimal.py <repo root> <contract dir>     (needs `jsonschema`; paths of a type are read from the repo)"""
import copy, json, pathlib, re, sys

REPO = pathlib.Path(sys.argv[1])
OUT = pathlib.Path(sys.argv[2])
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import semantic_check
from jsonschema import Draft202012Validator

SCHEMA = json.load(open(OUT / "contract.schema.json"))
V = {"root": Draft202012Validator({**{k: v for k, v in SCHEMA.items() if k != "$ref"}, "$ref": "#/$defs/RootNode"}),
     "child": Draft202012Validator(SCHEMA)}
S = "archkeel-contract-5"
NS = "native"

# ---- definition modules of the exchanged types, from the repository (read only) ----
modfile = json.load(open(OUT / "evidence/flatmap2.json"))["modfile"]
file2mod = {f: m for m, f in modfile.items()}
CRATE_DIR = {"eval": "native/eval/src", "model": "native/model/src", "contract": "native/contract/src", "facts": "native/facts/src"}


def definition(crate, name):
    """The module that defines a type: `pub struct|enum|type Name`, or `Name {` inside a record!/closed! macro (exactly one hit)."""
    hits = []
    for f in (REPO / CRATE_DIR[crate]).rglob("*.rs"):
        rel = str(f.relative_to(REPO))
        if rel.endswith("_tests.rs") or "/tests/" in rel or rel not in file2mod:
            continue
        text = f.read_text()
        direct = re.search(rf"^\s*pub(\([a-z]+\))? (struct|enum|type) {name}\b", text, re.M)
        macro = ("record!" in text or "closed!" in text) and re.search(rf"^\s+(pub(\([^)]*\))?\s+)?{name}\s*\{{", text, re.M)
        if direct or macro:
            hits.append(file2mod[rel])
    if len(hits) != 1:
        raise SystemExit(f"{crate}.{name}: {len(hits)} definitions {hits}")
    return f"{hits[0]}.{name}"


OWN = {"RunRows": "eval", "Evaluated": "eval", "RunGap": "eval", "SystemOutcome": "eval", "HygieneRows": "eval", "Shape": "eval",
       "WindowKind": "eval", "Conformity": "eval", "ModelTree": "model", "Reason": "model", "UmlTarget": "model", "Settings": "model",
       "TrojanHorses": "model", "Contract": "contract", "FixedRuntimeLoadRule": "contract", "InsideMount": "contract", "Rule": "contract",
       "RuleKind": "contract", "Facts": "facts"}
DEF = {n: definition(c, n) for n, c in OWN.items()}
BUILTIN = {"bool": "bool", "str": "str", "usize": "usize"}
STD = {"Option": "core::option::Option", "Result": "core::result::Result", "Vec": "alloc::vec::Vec", "BTreeMap": "alloc::collections::btree::map::BTreeMap",
       "String": "alloc::string::String"}


# ---- type text -> TypeShape, as the Rust collector writes it (read from tools/rustc-facts/src/written_visit.rs:92-110) ----
def split_args(s):
    out, d, cur = [], 0, ""
    for ch in s:
        if ch in "<([":
            d += 1
        if ch in ">)]":
            d -= 1
        if ch == "," and d == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def named(text, name):
    if name in BUILTIN:
        b = {"binding": "builtin", "target": BUILTIN[name]}
    elif name in STD:
        b = {"binding": "imported", "target": STD[name]}
    elif name in DEF:
        b = {"binding": "defined", "target": DEF[name]}
    else:
        b = {"binding": "unproven", "cause": "unsupported_form"}
    return {"shape": "named", "text": text, "binding": b}


def shape(text, written=None):
    written = written or text
    t = text.strip()
    inner = re.sub(r"^&\s*('[a-z]+\s+)?(mut\s+)?", "", t)
    if inner.startswith("["):
        return {**shape(inner[1:-1], written), "text": written}
    if inner.startswith("(") or inner.startswith("impl ") or re.fullmatch(r"[A-Z]", inner):
        return {"shape": "named", "text": written, "binding": {"binding": "unproven", "cause": "unsupported_form"}}
    m = re.fullmatch(r"([A-Za-z_][A-Za-z0-9_]*)(?:<(.*)>)?", inner)
    if not m:
        return {"shape": "named", "text": written, "binding": {"binding": "unproven", "cause": "unsupported_form"}}
    name, args = m.group(1), m.group(2)
    if args is None:
        return {**named(written, name)}
    targs = [a for a in split_args(args) if not a.startswith("'")]
    if not targs:
        return named(written, name)
    return {"shape": "applied", "text": written, "head": named(name, name), "args": [shape(a) for a in targs]}


def P(name, text):
    return {"name": name, "shape": shape(text)}


def op(id, name, params, returns, crate="eval"):
    return {"id": id, "name": name, "parameters": [P(a, b) for a, b in params], "returns": shape(returns),
            "binding": {"language": "rust", "qualified_name": f"native.archkeel_{crate}:{name}"}}


def ty(name, kind="opaque", **kw):
    crate = OWN[name]
    d = {"id": re.sub(r"(?<!^)(?=[A-Z])", "-", name).lower(), "name": name, "kind": kind,
         "binding": {"language": "rust", "qualified_name": DEF[name]}}
    d.update(kw)
    return d


def node(id, resp, **kw):
    d = {"schema": S, "id": id, "responsibilities": resp}
    d.update(kw)
    return d


eval_ = node("eval", ["Decide the verdict of each rule of a model."], forbidden_responsibilities=["Reconstruct source facts."], provides=[
    {"id": "verification", "name": "Verification", "operations": [
        op("evaluate-verification", "evaluate_verification",
           [("models", "Result<&'m ModelTree, &Reason>"), ("tree_hold", "Option<&Reason>"), ("test_scope", "Option<&Reason>"),
            ("uml", "Option<(String, &UmlTarget)>"), ("fixed", "Option<&FixedRuntimeLoadRule>")], "RunRows<'m>"),
        op("decide-run", "decide_run",
           [("rows", "RunRows<'m>"), ("models", "Result<&ModelTree, &Reason>"), ("contract_gap", "bool"),
            ("named_checks", "&BTreeMap<String, Reason>"), ("test_scope", "Option<&Reason>")], "Result<Evaluated<'m>, Option<RunGap>>"),
        op("decide-system", "decide_system", [("parts", "impl IntoIterator<Item = (Option<Conformity>, Option<Result<(), T>>)>")], "SystemOutcome<T>")]},
    {"id": "premises", "name": "Premises", "operations": [
        op("decide-reach", "decide_reach", [("contract", "&Contract"), ("facts", "&Facts"), ("settings", "&Settings")], "TrojanHorses"),
        op("static-serving", "static_serving", [("contract", "&Contract")], "Option<&str>")]},
    {"id": "hygiene", "name": "Hygiene", "operations": [
        op("contract-hygiene", "contract_hygiene",
           [("contract", "&Contract"), ("namespace_and_sdk", "(&str, &[String])"), ("tree", "Option<&ModelTree>"),
            ("mounts_and_index", "(&[InsideMount], Option<usize>)"), ("documents", "Option<&[(String, String)]>"),
            ("compares_baseline", "bool")], "HygieneRows")]},
    {"id": "rule-metadata", "name": "RuleMetadata", "operations": [
        op("shape", "shape", [("contract", "&Contract"), ("rule", "&Rule")], "Shape"),
        op("rule-window-kinds", "rule_window_kinds", [("kind", "RuleKind")], "Vec<WindowKind>")]}],
    types=[ty("RunRows"), ty("Evaluated"), ty("RunGap"), ty("SystemOutcome"), ty("HygieneRows"), ty("Shape"), ty("WindowKind"),
           ty("Conformity", "enumeration", values=["Pass", "ConditionalPass", "Unknown", "Fail"])],
    requires=[{"component": "model", "rationale": "Read the model, the scope proof and the reasons (AD-363)."},
              {"component": "contract", "rationale": "Read the typed rules of the contract (AD-359)."},
              {"component": "facts", "rationale": "Read typed facts (AD-370)."}])
core = node("core", ["Run one request: scan, model, evaluate, report."], forbidden_responsibilities=["Decide a verdict."],
            requires=[{"component": "eval", "rationale": "Ask Eval to decide the rules of the run (AD-370).",
                       "through": ["verification.evaluate-verification", "verification.decide-run", "verification.decide-system",
                                   "premises.decide-reach", "premises.static-serving", "hygiene.contract-hygiene", "rule-metadata.rule-window-kinds"]},
                      {"component": "model", "rationale": "Derive the model of the run (AD-363)."},
                      {"component": "contract", "rationale": "Parse the contract bytes (AD-359)."},
                      {"component": "facts", "rationale": "Link frame locations to evidence (AD-422)."}],
            required_interfaces=[
                {"provider": "eval", "interface": "verification", "operations": ["evaluate-verification", "decide-run", "decide-system"],
                 "rationale": "The run needs the rule rows, the run decision and the system verdict."},
                {"provider": "eval", "interface": "premises", "operations": ["decide-reach", "static-serving"], "rationale": "The run needs the reach decision and the static serving premise."},
                {"provider": "eval", "interface": "hygiene", "operations": ["contract-hygiene"], "rationale": "The run publishes evaluated hygiene findings."},
                {"provider": "eval", "interface": "rule-metadata", "operations": ["rule-window-kinds"], "rationale": "The rule catalog names the windows of each rule kind."}],
            presentation={"positions": [{"id": "core", "x": 120, "y": 80}, {"id": "eval", "x": 360, "y": 80}]})
report = node("report", ["Present the ruling and the topology of a run."], forbidden_responsibilities=["Decide a verdict."],
              requires=[{"component": "eval", "rationale": "Read outcomes and the shape of a rule (AD-359, AD-381).", "through": ["rule-metadata.shape"]}],
              required_interfaces=[{"provider": "eval", "interface": "rule-metadata", "operations": ["shape"], "rationale": "The report draws the shape of a rule."}])
model = node("model", ["Assign ownership and derive the observed topology."], types=[ty("ModelTree"), ty("Reason"), ty("UmlTarget"), ty("Settings"), ty("TrojanHorses")])
contract = node("contract", ["Parse and hold the typed contract."], types=[ty("Contract"), ty("FixedRuntimeLoadRule"), ty("InsideMount"), ty("Rule"), ty("RuleKind")])
facts = node("facts", ["Define the typed facts once."], types=[ty("Facts")])
root = node("archkeel", ["Check the architecture of a repository for coding agents."],
            scan={"language": "rust", "roots": ["native"], "namespace": NS},
            rules=[{"id": "req-complete", "kind": "complete_requires", "rationale": "A component uses another only where requires says so."},
                   {"id": "only-public", "kind": "interface_boundary", "rationale": "A component is used only through its provided interfaces."},
                   {"id": "no-cycles", "kind": "no_component_cycles", "rationale": "Components stay acyclic."}])
for n in (root,):
    pass
VALID = {".archkeel.json": ("root", root), "native/eval/.archkeel.json": ("child", eval_), "native/core/.archkeel.json": ("child", core),
         "native/report/.archkeel.json": ("child", report), "native/model/.archkeel.json": ("child", model),
         "native/contract/.archkeel.json": ("child", contract), "native/facts/.archkeel.json": ("child", facts)}


def wr(base, path, doc):
    p = OUT / base / path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(doc, indent=2) + "\n")


# ---- violations: (id, test, expected token, changed node path, mutate) ----
def at(doc, *keys):
    for k in keys:
        doc = doc[k]
    return doc


E, C, R, M = "native/eval/.archkeel.json", "native/core/.archkeel.json", "native/report/.archkeel.json", "native/model/.archkeel.json"
op0 = lambda d: d["provides"][0]["operations"][0]
structural = [
    ("S01-stored-path", "'path' was unexpected", E, lambda d: d.__setitem__("path", "native/eval")),
    ("S02-stored-parent", "'parent' was unexpected", E, lambda d: d.__setitem__("parent", "archkeel")),
    ("S03-public-is-derived", "'public' was unexpected", E, lambda d: d.__setitem__("public", ["native.archkeel_eval:decide_run"])),
    ("S04-packages-are-derived", "'packages' was unexpected", E, lambda d: d.__setitem__("packages", ["native.archkeel_eval"])),
    ("S05-decided-by-is-no-proof", "'decided_by' was unexpected", E, lambda d: d.__setitem__("decided_by", "architect")),
    ("S06-missing-id", "'id' is a required property", E, lambda d: d.pop("id")),
    ("S07-wrong-marker", "'archkeel-contract-5' was expected", E, lambda d: d.__setitem__("schema", "archkeel-contract-4")),
    ("S08-id-not-a-slug", "does not match", E, lambda d: d.__setitem__("id", "Eval")),
    ("S09-rules-only-in-root", "'rules' was unexpected", E, lambda d: d.__setitem__("rules", [])),
    ("S10-interface-without-operation", "should be non-empty", E, lambda d: d["provides"][0].__setitem__("operations", [])),
    ("S11-type-written-as-text", "'shape' is a required property", E, lambda d: (op0(d)["parameters"][0].pop("shape"), op0(d)["parameters"][0].__setitem__("type", "Result<&ModelTree, &Reason>"))),
    ("S12-shape-tag-not-in-facts", "is not valid under any of the given schemas", E, lambda d: op0(d)["parameters"][0].__setitem__("shape", {"shape": "tuple", "text": "(A, B)"})),
    ("S13-own-error-list", "'errors' was unexpected", E, lambda d: op0(d).__setitem__("errors", [shape("Reason")])),
    ("S14-binding-with-path", "'path' was unexpected", E, lambda d: op0(d)["binding"].__setitem__("path", "native/eval/src/run.rs")),
    ("S15-enumeration-with-fields", "should not be valid", E, lambda d: at(d, "types")[7].__setitem__("fields", [{"name": "x", "shape": shape("bool")}])),
    ("S16-opaque-with-values", "should not be valid", E, lambda d: at(d, "types")[0].__setitem__("values", ["A"])),
    ("S17-through-bare-name", "does not match", C, lambda d: d["requires"][0].__setitem__("through", ["decide-run"])),
    ("S18-need-carries-a-grant-field", "'through' was unexpected", C, lambda d: d["required_interfaces"][0].__setitem__("through", ["verification.decide-run"])),
    ("S19-presentation-with-a-relation", "'requires' was unexpected", C, lambda d: d["presentation"].__setitem__("requires", [])),
    ("S20-scan-root-escapes", "does not match", E, lambda d: d.__setitem__("scan", {"language": "rust", "roots": ["../x"], "namespace": "native"})),
    ("S21-rule-with-decided-by", "'decided_by' was unexpected", ".archkeel.json", lambda d: d["rules"][0].__setitem__("decided_by", "architect")),
]
semantic = [
    ("M01-duplicate-operation-id", "S1", E, lambda d: d["provides"][0]["operations"].append(copy.deepcopy(op0(d)))),
    ("M02-through-names-no-operation", "S3", C, lambda d: d["requires"][0].__setitem__("through", ["verification.no-such-operation"])),
    ("M03-need-without-grant", "S5", R, lambda d: d.__setitem__("requires", [])),
    ("M04-need-not-covered-by-through", "S5", R, lambda d: d["requires"][0].__setitem__("through", ["premises.static-serving"])),
    ("M05-need-names-no-operation", "S4", C, lambda d: d["required_interfaces"][0]["operations"].append("no-such-operation")),
    ("M06-shape-target-not-declared", "S6", M, lambda d: d.__setitem__("types", [t for t in d["types"] if t["name"] != "Reason"])),
    ("M07-observed-id-in-a-shape", "S7", E, lambda d: _defid(d)),
    ("M08-type-of-another-component-without-grant", "S8", E, lambda d: d.__setitem__("requires", [r for r in d["requires"] if r["component"] != "model"])),
    ("M09-binding-outside-the-owner", "S9", E, lambda d: op0(d)["binding"].__setitem__("qualified_name", "native.archkeel_core:evaluate_verification")),
    ("M10-requires-unknown-component", "S2", C, lambda d: d["requires"].append({"component": "nosuch", "rationale": "x"})),
    ("M11-self-require", "S2", E, lambda d: d["requires"].append({"component": "eval", "rationale": "x"})),
    ("M12-position-of-unknown-component", "S10", C, lambda d: d["presentation"]["positions"].append({"id": "ghost", "x": 1, "y": 1})),
]


def _defid(d):
    def find(s):
        if isinstance(s, dict):
            if s.get("shape") == "named" and s["binding"]["binding"] == "defined":
                s["binding"]["definition_id"] = "a" * 64
                return True
            for v in s.values():
                if find(v):
                    return True
        elif isinstance(s, list):
            for v in s:
                if find(v):
                    return True
        return False
    find(op0(d)["parameters"][1])


def structural_test(nodes):
    errs = []
    for path, (entry, doc) in nodes.items():
        for e in V[entry].iter_errors(doc):
            errs.append((path, f"{list(e.absolute_path)} {e.message}"))
    return errs


def semantic_test(nodes):
    return semantic_check.check({p: d for p, (_, d) in nodes.items()}, repo=REPO, namespace=NS)


results = {"valid": {}, "structural": [], "semantic": []}
for p, (_, d) in VALID.items():
    wr("examples/minimal/valid", p, d)
vs, vm = structural_test(VALID), semantic_test(VALID)
results["valid"] = {"structural_errors": len(vs), "semantic_errors": [x for x in vm if x[0] == "ERROR"], "unknown": [x for x in vm if x[0] == "UNKNOWN"]}
for id, token, path, mut in structural:
    nodes = copy.deepcopy(VALID)
    entry, doc = nodes[path]
    mut(doc)
    wr(f"examples/minimal/violations/{id}", path, doc)
    errs = structural_test(nodes)
    ok = any(token in m for _, m in errs)
    results["structural"].append({"id": id, "expected": token, "structural_fails": bool(errs), "for_stated_reason": ok, "first": errs[0][1][:110] if errs else ""})
for id, code, path, mut in semantic:
    nodes = copy.deepcopy(VALID)
    entry, doc = nodes[path]
    mut(doc)
    wr(f"examples/minimal/violations/{id}", path, doc)
    st = structural_test(nodes)
    sm = [x for x in semantic_test(nodes) if x[0] == "ERROR"]
    base = [x for x in vm if x[0] == "ERROR"]
    new = [x for x in sm if x not in base]
    ok = any(x[1] == code for x in new)
    results["semantic"].append({"id": id, "expected": code, "structural_passes": not st, "semantic_fails": bool(new),
                                "for_stated_reason": ok, "codes": sorted({x[1] for x in new}), "first": (new[0][3][:110] if new else "")})
json.dump(results, open(OUT / "examples/minimal/RESULTS.json", "w"), indent=1)
bad = [r for r in results["structural"] if not (r["structural_fails"] and r["for_stated_reason"])] + \
      [r for r in results["semantic"] if not (r["structural_passes"] and r["semantic_fails"] and r["for_stated_reason"])]
print("valid tree: structural errors", len(vs), "| semantic errors", len(results["valid"]["semantic_errors"]), "| UNKNOWN", len(results["valid"]["unknown"]))
print("structural violations:", len(results["structural"]), "| semantic violations:", len(results["semantic"]), "| not as stated:", len(bad))
for b in bad:
    print("  BAD", b)
