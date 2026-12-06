"""Write the PROPOSED examples (positive tree + one negative per rule), validate them against contract.schema.json
with python `jsonschema` (Draft 2020-12), and run the Core `contract_v2` operation on the tree.
Run from the repository root:  uv run --locked python <this file>
Nothing here changes the repository."""
import copy, json, pathlib, sys

HERE = pathlib.Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness  # prebuilt-Core harness from the earlier review (git init + contract_v2 request)
from jsonschema import Draft202012Validator

SCHEMA = json.load(open(HERE / "contract.schema.json"))
S = "archkeel-contract-5"
ENTRY = {
    "root": Draft202012Validator({**{k: v for k, v in SCHEMA.items() if k != "$ref"}, "$ref": "#/$defs/RootNode"}),
    "child": Draft202012Validator(SCHEMA),
}


def op(id, name, params, returns, binding):
    d = {"id": id, "name": name, "parameters": params,
         "binding": {"language": "rust", "qualified_name": binding}}
    if returns:
        d["returns"] = returns
    return d


def p(name, ref=None, **kw):
    t = {"ref": ref} if ref else {"builtin": kw.pop("builtin")}
    t.update(kw)
    return {"name": name, "type": t}


# ---- positive tree: the real structure of OUR repository (crates are the components) ----
root = {"schema": S, "id": "archkeel", "responsibilities": ["Check the architecture of a repository for coding agents."],
        "rules": [
            {"id": "req-complete", "kind": "complete_requires", "rationale": "A component uses another only where requires says so."},
            {"id": "only-public", "kind": "interface_boundary", "rationale": "A component is used only through its provided interfaces."},
            {"id": "no-cycles", "kind": "no_component_cycles", "rationale": "Components stay acyclic."}]}
eval_ = {"schema": S, "id": "eval", "responsibilities": ["Decide the verdict of each rule of a model."],
         "forbidden_responsibilities": ["Reconstruct source facts."],
         "provides": [{"id": "verification", "name": "Verification", "operations": [
             op("static-serving", "static_serving", [p("contract", "contract.contract")],
                {"builtin": "text", "optional": True}, "native.archkeel_eval:static_serving"),
             op("decide-reach", "decide_reach",
                [p("contract", "contract.contract"), p("facts", "facts.facts"), p("settings", "model.settings")],
                {"ref": "model.trojan-horses"}, "native.archkeel_eval:decide_reach")]}],
         "requires": [{"component": "model", "rationale": "Read the model and its scope proof (AD-363)."},
                      {"component": "contract", "rationale": "Read the typed rules of the contract (AD-359)."},
                      {"component": "facts", "rationale": "Read typed facts (AD-370)."}]}
core = {"schema": S, "id": "core", "responsibilities": ["Run one request: scan, model, evaluate, report."],
        "forbidden_responsibilities": ["Decide a verdict."],
        "requires": [{"component": "eval", "rationale": "Ask Eval to decide the rules of the run (AD-370).",
                      "through": ["verification.decide-reach", "verification.static-serving"]},
                     {"component": "model", "rationale": "Derive the model of the run (AD-363)."},
                     {"component": "contract", "rationale": "Parse the contract bytes (AD-359)."},
                     {"component": "facts", "rationale": "Link frame locations to evidence (AD-422)."}],
        "required_interfaces": [{"provider": "eval", "interface": "verification",
                                 "operations": ["decide-reach", "static-serving"],
                                 "rationale": "The run needs the reach decision and the static serving premise."}],
        "presentation": {"positions": [{"id": "core", "x": 120, "y": 80}]}}


def stub(id, resp, types=None):
    d = {"schema": S, "id": id, "responsibilities": [resp]}
    if types:
        d["types"] = [{"id": t, "name": "".join(w.title() for w in t.split("-")), "kind": "opaque", "exposed": True} for t in types]
    return d


model = stub("model", "Assign ownership and derive the observed topology.", ["settings", "trojan-horses"])
contract = stub("contract", "Parse and hold the typed contract.", ["contract"])
facts = stub("facts", "Define the typed facts once.", ["facts"])
TREE = {".archkeel.json": ("root", root), "native/eval/.archkeel.json": ("child", eval_),
        "native/core/.archkeel.json": ("child", core), "native/model/.archkeel.json": ("child", model),
        "native/contract/.archkeel.json": ("child", contract), "native/facts/.archkeel.json": ("child", facts)}

results = []


HINT = {"N01": "'path'", "N02": "'parent'", "N03": "'public'", "N04": "'packages'", "N05": "'planned'", "N06": "'decided_by'",
        "N07": "'id' is a required", "N08": "'archkeel-contract-5' was expected", "N09": "does not match", "N10": "'rules'",
        "N11": "'declarations'", "N12": "non-unique", "N13": "non-empty", "N14": "not valid under any", "N15": "not valid under any",
        "N16": "does not match", "N17": "'path'", "N18": "should not be valid", "N19": "'fields' is a required", "N20": "should not be valid",
        "N21": "does not match", "N22": "does not match", "N23": "'through'", "N24": "'rationale' is a required", "N25": "'requires'",
        "N26": "'y' is a required", "N27": "does not match", "N28": "does not match", "N29": "is not one of", "N30": "'decided_by'"}


def check(label, entry, doc, expect, rule="", note=""):
    errs = list(ENTRY[entry].iter_errors(doc))
    # `unevaluatedProperties` reports one summary error; prefer the specific error under it.
    specific = [e for e in errs if not e.message.startswith("Unevaluated properties")]
    shown = sorted(specific or errs, key=lambda e: -len(e.absolute_path))
    text = " | ".join(f"{list(e.absolute_path)} {e.message}" for e in errs)
    ok = not errs
    status = "accepts" if ok else "rejects"
    good = (expect == "accept" and ok) or (expect == "reject" and not ok) or (expect == "semantic" and ok)
    hint = HINT.get(label[:3])
    intended = True if not hint else any(hint in f"{list(e.absolute_path)} {e.message}" for e in errs)
    results.append({"label": label, "entry": entry, "rule": rule, "expect": expect, "schema": status,
                    "as_expected": good and intended, "intended_cause": intended,
                    "path": ("/" + "/".join(map(str, shown[0].absolute_path))) if shown and shown[0].absolute_path else "",
                    "first_error": (shown[0].message[:140] if shown else ""), "note": note})
    return good


def write(path, doc):
    q = HERE / path
    q.parent.mkdir(parents=True, exist_ok=True)
    q.write_text(json.dumps(doc, indent=2) + "\n")


# 1. positive examples
for rel, (entry, doc) in TREE.items():
    write("examples/proposed/positive/" + rel, doc)
    check("positive " + (rel or "root"), entry, doc, "accept", "positive")

# 2. negatives. Each: (file, entry, rule, expect, mutate(copy of base doc), note)
base_child = lambda: copy.deepcopy(eval_)
base_core = lambda: copy.deepcopy(core)
base_root = lambda: copy.deepcopy(root)


def setk(k, v):
    def f(d):
        d[k] = v
    return f


def pop(k):
    def f(d):
        d.pop(k)
    return f


neg = [
    ("N01-no-stored-path", "child", "A: no stored path or parent", "reject", base_child, setk("path", "native/eval"), "containment comes from the directory"),
    ("N02-no-stored-parent", "child", "A: no stored path or parent", "reject", base_child, setk("parent", "archkeel"), ""),
    ("N03-public-is-derived", "child", "B: public derived from provides", "reject", base_child, setk("public", ["native.archkeel_eval:decide_reach"]), ""),
    ("N04-packages-are-derived", "child", "A: identity from Cargo.toml", "reject", base_child, setk("packages", ["native.archkeel_eval"]), ""),
    ("N05-planned-is-derived", "child", "B: planned = interface without binding", "reject", base_child, setk("planned", ["x"]), ""),
    ("N06-decided-by-is-no-proof", "child", "D: no authorization text in the contract", "reject", base_child, setk("decided_by", "architect"), ""),
    ("N07-missing-id", "child", "required key", "reject", base_child, pop("id"), ""),
    ("N08-wrong-marker", "child", "schema marker", "reject", base_child, setk("schema", "archkeel-contract-4"), ""),
    ("N09-id-not-a-slug", "child", "id slug", "reject", base_child, setk("id", "Eval"), ""),
    ("N10-rules-only-in-root", "child", "root-only rules", "reject", base_child, setk("rules", []), "schema can say it only per entry point"),
    ("N11-declarations-only-in-root", "child", "root-only declarations", "reject", base_child, setk("declarations", {}), ""),
    ("N12-duplicate-responsibilities", "child", "unique responsibilities", "reject", base_child, setk("responsibilities", ["a", "a"]), ""),
    ("N13-interface-without-operation", "child", "interface needs an operation", "reject",
     base_child, lambda d: d["provides"][0].__setitem__("operations", []), ""),
    ("N14-type-written-as-text", "child", "B: no parallel string and structure for a type", "reject",
     base_child, lambda d: d["provides"][0]["operations"][0]["parameters"][0].__setitem__("type", "Option<&Contract>"), "the string form of today's signature"),
    ("N15-type-ref-extra-key", "child", "TypeRef is closed", "reject",
     base_child, lambda d: d["provides"][0]["operations"][0]["parameters"][0]["type"].__setitem__("lifetime", "'a"), "lifetimes have no form"),
    ("N16-operation-id-not-a-slug", "child", "operation id slug", "reject",
     base_child, lambda d: d["provides"][0]["operations"][0].__setitem__("id", "StaticServing"), ""),
    ("N17-binding-with-path", "child", "A: no path in a binding", "reject",
     base_child, lambda d: d["provides"][0]["operations"][0]["binding"].__setitem__("path", "native/eval/src/premises.rs"), ""),
    ("N18-enumeration-with-fields", "child", "type kind: enumeration has values, not fields", "reject",
     base_child, lambda d: d.__setitem__("types", [{"id": "gap", "name": "Gap", "kind": "enumeration", "values": ["A"], "fields": [{"name": "x", "type": {"builtin": "bool"}}]}]), ""),
    ("N19-record-without-fields", "child", "type kind: record has fields", "reject",
     base_child, lambda d: d.__setitem__("types", [{"id": "gap", "name": "Gap", "kind": "record"}]), ""),
    ("N20-opaque-with-values", "child", "type kind: opaque has neither", "reject",
     base_child, lambda d: d.__setitem__("types", [{"id": "gap", "name": "Gap", "kind": "opaque", "values": ["A"]}]), ""),
    ("N21-through-bare-name", "child", "B: through is interface.operation", "reject",
     base_core, lambda d: d["requires"][0].__setitem__("through", ["decide_reach"]), "today's free text"),
    ("N22-through-three-segments", "child", "B: through is local to the provider", "reject",
     base_core, lambda d: d["requires"][0].__setitem__("through", ["eval.verification.decide-reach"]), "the provider is already named by `component`"),
    ("N23-need-carries-a-grant-field", "child", "B: a need grants nothing", "reject",
     base_core, lambda d: d["required_interfaces"][0].__setitem__("through", ["verification.decide-reach"]), ""),
    ("N24-need-without-rationale", "child", "need needs a reason", "reject",
     base_core, lambda d: d["required_interfaces"][0].pop("rationale"), ""),
    ("N25-presentation-with-a-relation", "child", "B: presentation is layout only", "reject",
     base_core, lambda d: d["presentation"].__setitem__("requires", [{"component": "eval", "rationale": "x"}]), ""),
    ("N26-position-without-y", "child", "position has x and y", "reject",
     base_core, lambda d: d["presentation"]["positions"][0].pop("y"), ""),
    ("N27-scan-root-escapes", "child", "scan: measuring area stays in the repository", "reject",
     base_child, setk("scan", {"language": "rust", "roots": ["../outside"], "namespace": "native"}), ""),
    ("N28-scan-root-absolute", "child", "scan: measuring area stays in the repository", "reject",
     base_child, setk("scan", {"language": "rust", "roots": ["/etc"], "namespace": "native"}), ""),
    ("N29-rule-kind-not-modelled", "root", "rule kinds", "reject",
     base_root, lambda d: d["rules"].append({"id": "layers", "kind": "layer_order", "rationale": "x"}), "layer_order exists in Core; NOT MODELLED here"),
    ("N30-rule-with-decided-by", "root", "D: no authorization text in rules", "reject",
     base_root, lambda d: d["rules"][0].__setitem__("decided_by", "architect"), "Core REQUIRES decided_by today (battery7 Q1)"),
]
# semantic: the schema ACCEPTS; Core has to refuse (NOT YET CHECKED: Core does not read these keys today)
sem = [
    ("M01-duplicate-operation-id", "child", "S8", base_child,
     lambda d: d["provides"][0]["operations"].append(copy.deepcopy(d["provides"][0]["operations"][0])), "uniqueItems compares whole objects; a repeated id with other content would also pass"),
    ("M02-through-names-no-operation", "child", "S3", base_core,
     lambda d: d["requires"][0].__setitem__("through", ["verification.no-such-operation"]), "the cross-file reference JSON cannot resolve"),
    ("M03-need-without-grant", "child", "S5", base_core,
     lambda d: d["requires"].pop(0), "a visible contradiction: the need has no grant"),
    ("M04-grant-to-unknown-component", "child", "S2", base_core,
     lambda d: d["requires"].append({"component": "nosuch", "rationale": "x"}), "today Core refuses this (measured, N7)"),
    ("M05-type-ref-to-unknown-type", "child", "S6", base_child,
     lambda d: d["provides"][0]["operations"][0]["parameters"][0].__setitem__("type", {"ref": "model.no-such-type"}), ""),
    ("M06-errors-repeat-a-result-type", "child", "S7", base_child,
     lambda d: d["provides"][0]["operations"][0].update({"returns": {"result": {"ok": {"builtin": "text"}, "err": {"ref": "model.settings"}}}, "errors": [{"ref": "model.settings"}]}),
     "the redundant error list the owner wants to avoid"),
    ("M07-self-require", "child", "S8", base_core,
     lambda d: d["requires"].append({"component": "core", "rationale": "x"}), "today Core refuses this (measured, N8)"),
    ("M08-type-of-other-component-without-grant", "child", "S11", base_child,
     lambda d: d.__setitem__("requires", []), "eval names model.settings but may not use model"),
    ("M09-type-id-repeats-interface-id", "child", "S1", base_child,
     lambda d: d.__setitem__("types", [{"id": "verification", "name": "V", "kind": "opaque"}]), ""),
    ("M10-position-of-unknown-component", "child", "S10", base_core,
     lambda d: d["presentation"]["positions"].append({"id": "ghost", "x": 1, "y": 1}), ""),
]
for file, entry, rule, _expect, make, mut, note in neg:
    d = make()
    mut(d)
    write(f"examples/proposed/negative/{file}.json", d)
    check(file, entry, d, "reject", rule, note)
for file, entry, rule, make, mut, note in sem:
    d = make()
    mut(d)
    write(f"examples/proposed/semantic/{file}.json", d)
    check(file, entry, d, "semantic", rule, note)

# 3. what Core accepts today of the proposal: strip N and A keys, add what Core still requires
sub = copy.deepcopy({rel: doc for rel, (e, doc) in TREE.items()})
for rel, d in sub.items():
    for k in ("provides", "types", "required_interfaces", "presentation"):
        d.pop(k, None)
    d.setdefault("forbidden_responsibilities", [])
    for r in d.get("rules", []):
        r["provenance"] = ["README.md"]
        r["decided_by"] = "architect"
for rel, d in sub.items():
    write("examples/proposed/core-subset/" + rel, d)
dsub, _ = harness.run(sub)
full, _ = harness.run({rel: doc for rel, (e, doc) in TREE.items()})
fmt = lambda d: "completed" if d["outcome"] == "completed" else "refused: " + "; ".join(f"[{i['kind']}] {i['path']}: {i['message']}" for i in d["issues"])
core_res = {"proposed-full-tree": fmt(full), "core-subset (E parts only)": fmt(dsub)}
# the subset against the proposal schema: rules carry decided_by/provenance -> the proposal tightens them
def _why(rel, d):
    errs = [e for e in ENTRY[TREE[rel][0]].iter_errors(d) if not e.message.startswith("Unevaluated")]
    return "accepts" if not list(ENTRY[TREE[rel][0]].iter_errors(d)) else "rejects: " + (f"{list(errs[0].absolute_path)} {errs[0].message[:90]}" if errs else "unevaluated")
sub_schema = {rel: _why(rel, d) for rel, d in sub.items()}
json.dump({"schema_checks": results, "core": core_res, "core_subset_vs_proposal_schema": sub_schema},
          open(HERE / "examples/RESULTS.json", "w"), indent=1)
n = len(results)
bad = [r for r in results if not r["as_expected"]]
print(f"schema checks: {n}; as expected: {n - len(bad)}; NOT as expected: {len(bad)}")
for r in bad:
    print("  UNEXPECTED", r)
print("core:", json.dumps(core_res, indent=1))
print("subset vs proposal schema:", json.dumps(sub_schema, indent=1))
