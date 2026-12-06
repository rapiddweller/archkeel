"""Generate the compact Core-to-Eval contract (root, eval, core, report + owners of the exchanged types), then run THREE separate tests:
  1. structural: jsonschema (Draft 2020-12) against contract.schema.json, one node at a time
  2. semantic: scripts/semantic_check.py over the whole tree (only for trees that pass test 1)
  3. Rust: the grammar types read each node with serde (only when a binary is given in env GRAMMAR_CHECK); reported, not a verdict
Authorized public names come from the flat contract (`public` lists), never from internal definition paths.
usage: python3 make_minimal.py <repo root> <contract dir>"""
import copy, json, os, pathlib, re, subprocess, sys

REPO = pathlib.Path(sys.argv[1])
OUT = pathlib.Path(sys.argv[2])
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import semantic_check
from jsonschema import Draft202012Validator

SCHEMA = json.load(open(OUT / "contract.schema.json"))
V = {"root": Draft202012Validator({**{k: v for k, v in SCHEMA.items() if k != "$ref"}, "$ref": "#/$defs/RootNode"}),
     "child": Draft202012Validator(SCHEMA)}
S, NS = "archkeel-contract-5", "native"
flat = json.load(open(REPO / "native/architecture-contract.json"))
PUBLIC = [e for c in flat["components"] for e in c.get("public", [])]


def authorized(crate, name):
    """The authorized public name in the flat contract. The crate root is the one public path (AD-608): `native.archkeel_<crate>:Name`.
    Entries of the internal parts (`native.archkeel_eval.run:Name`) are internal publications, not the authorized public name.
    If the root form is absent and exactly one entry exists in the crate, that one; otherwise None (the item has no authorized public name)."""
    root = f"native.archkeel_{crate}:{name}"
    if root in PUBLIC:
        return root
    hits = [e for e in PUBLIC if e.startswith(f"native.archkeel_{crate}") and e.endswith(f":{name}")]
    return hits[0] if len(hits) == 1 else None


def kebab(n):
    return re.sub(r"(?<!^)(?=[A-Z])", "-", n).lower()


unbound = []


def ty(crate, name, kind="opaque", **kw):
    d = {"kind": kind, "id": kebab(name), "name": name}
    d.update(kw)
    a = authorized(crate, name)
    if a:
        d["binding"] = {"language": "rust", "name": a}
    else:
        unbound.append(f"{crate}:{name}")
    return {k: d[k] for k in ("kind", "id", "name", "fields", "values", "binding") if k in d}


def op(id, name, params=None, returns=None, bind=True):
    d = {"id": id, "name": name}
    if params is not None:
        d["parameters"] = [{"name": a, "type": b} for a, b in params]
    if returns is not None:
        d["returns"] = returns
    if bind:
        d["binding"] = {"language": "rust", "name": authorized("eval", name)}
    return d


def node(id, resp, **kw):
    d = {"schema": S, "id": id, "responsibilities": resp}
    d.update(kw)
    return d


inv = json.load(open(OUT / "evidence/interface-inventory.json"))["eval_root_public"]
eval_types = [ty("eval", n, "enumeration", values=["Pass", "ConditionalPass", "Unknown", "Fail"]) if n == "Conformity" else ty("eval", n)
              for n, v in inv.items() if v["class"] == "type"]
eval_types.append({"kind": "record", "id": "verify-request", "name": "VerifyRequest", "fields": [
    {"name": "models", "type": {"result": ["model.model-tree", "model.reason"]}},
    {"name": "uml", "type": {"optional": {"tuple": ["text", "model.uml-target"]}}},
    {"name": "fixed_runtime_load", "type": {"optional": "contract.fixed-runtime-load-rule"}},
    {"name": "tree_hold", "type": {"optional": "model.reason"}},
    {"name": "test_scope", "type": {"optional": "model.reason"}},
    {"name": "input_holds", "type": {"map": ["text", "model.reason"]}},
    {"name": "contract_gap", "type": "bool"},
    {"name": "allowance_paths", "type": {"list": "text"}}]})
eval_types.append(ty("eval", "HygieneRows"))  # no authorized public name today: stays unbound

eval_ = node("eval", ["Decide the verdict of each rule and of the run."], forbidden_responsibilities=["Reconstruct source facts."], provides=[
    {"id": "verification", "name": "Verification", "operations": [
        {"id": "verify", "name": "verify", "parameters": [{"name": "request", "type": "verify-request"}],
         "returns": {"result": ["evaluated", {"optional": "run-gap"}]}},
        op("decide-system", "decide_system"),
        op("decide-reach", "decide_reach", [("contract", "contract.contract"), ("facts", "facts.facts"), ("settings", "model.settings")], "model.trojan-horses")]},
    {"id": "rules", "name": "Rules", "operations": [
        op("contract-hygiene", "contract_hygiene",
           [("contract", "contract.contract"), ("namespace_and_sdk", {"tuple": ["text", {"list": "text"}]}),
            ("tree", {"optional": "model.model-tree"}), ("mounts_and_index", {"tuple": [{"list": "contract.inside-mount"}, {"optional": "integer"}]}),
            ("documents", {"optional": {"list": {"tuple": ["text", "text"]}}}), ("compares_baseline", "bool")], "hygiene-rows"),
        op("shape", "shape", [("contract", "contract.contract"), ("rule", "contract.rule")], "shape"),
        op("rule-window-kinds", "rule_window_kinds", [("kind", "contract.rule-kind")], {"list": "window-kind"})]}],
    types=eval_types,
    requires=[{"component": "model", "rationale": "Read the model, the scope proof and the reasons (AD-363)."},
              {"component": "contract", "rationale": "Read the typed rules of the contract (AD-359)."},
              {"component": "facts", "rationale": "Read typed facts (AD-370)."}])
core = node("core", ["Run one request: scan, model, evaluate, report."], forbidden_responsibilities=["Decide a verdict."],
            requires=[{"component": "eval", "rationale": "Ask Eval to decide the run (AD-370).",
                       "through": ["verification.verify", "verification.decide-system", "verification.decide-reach",
                                   "rules.contract-hygiene", "rules.rule-window-kinds"]},
                      {"component": "model", "rationale": "Derive the model of the run (AD-363)."},
                      {"component": "contract", "rationale": "Parse the contract bytes (AD-359)."},
                      {"component": "facts", "rationale": "Link frame locations to evidence (AD-422)."},
                      {"component": "report", "rationale": "Write the ruling only through the report (AD-388)."}],
            required_interfaces=[
                {"provider": "eval", "interface": "verification", "operations": ["verify", "decide-system", "decide-reach"],
                 "rationale": "The run needs the run decision, the system verdict and the reach decision."},
                {"provider": "eval", "interface": "rules", "operations": ["contract-hygiene", "rule-window-kinds"],
                 "rationale": "The run publishes hygiene findings and names the windows of each rule kind."}],
            presentation={"positions": [{"id": "core", "x": 120, "y": 80}, {"id": "eval", "x": 360, "y": 80}, {"id": "report", "x": 600, "y": 80}]})
report = node("report", ["Render the ruling and the sections of a run."], forbidden_responsibilities=["Decide or change a verdict."],
              requires=[{"component": "eval", "rationale": "Draw the shape of a rule (AD-359, AD-381).", "through": ["rules.shape"]}],
              required_interfaces=[{"provider": "eval", "interface": "rules", "operations": ["shape"], "rationale": "The report draws the shape of a rule."}])
model = node("model", ["Assign ownership and derive the observed topology."],
             types=[ty("model", n) for n in ("ModelTree", "Reason", "UmlTarget", "Settings", "TrojanHorses")])
contract = node("contract", ["Parse and hold the typed contract."],
                types=[ty("contract", n) for n in ("Contract", "FixedRuntimeLoadRule", "InsideMount", "Rule", "RuleKind")])
facts = node("facts", ["Define the typed facts once."], types=[ty("facts", "Facts")])
root = node("archkeel", ["Check the architecture of a repository for coding agents."],
            scan={"language": "rust", "roots": ["native"], "namespace": NS},
            rules=[{"id": "req-complete", "kind": "complete_requires", "rationale": "A component uses another only where requires says so."},
                   {"id": "only-public", "kind": "interface_boundary", "rationale": "A component is used only through its provided interfaces."},
                   {"id": "no-cycles", "kind": "no_component_cycles", "rationale": "Components stay acyclic."}])
VALID = {".archkeel.json": ("root", root), "native/eval/.archkeel.json": ("child", eval_), "native/core/.archkeel.json": ("child", core),
         "native/report/.archkeel.json": ("child", report), "native/model/.archkeel.json": ("child", model),
         "native/contract/.archkeel.json": ("child", contract), "native/facts/.archkeel.json": ("child", facts)}


def compact(o, indent=0, width=100):
    """Readable JSON: an object or array that fits on one line stays on one line."""
    one = json.dumps(o, ensure_ascii=False)
    if len(one) + indent <= width or not isinstance(o, (dict, list)):
        return one
    pad = " " * (indent + 2)
    if isinstance(o, dict):
        body = ",\n".join(f"{pad}{json.dumps(k)}: {compact(v, indent + 2, width)}" for k, v in o.items())
        return "{\n" + body + "\n" + " " * indent + "}"
    return "[\n" + ",\n".join(pad + compact(v, indent + 2, width) for v in o) + "\n" + " " * indent + "]"


def wr(base, path, doc):
    p = OUT / base / path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(compact(doc) + "\n")


E, C, R, M = "native/eval/.archkeel.json", "native/core/.archkeel.json", "native/report/.archkeel.json", "native/model/.archkeel.json"
op_ = lambda d, i, o: d["provides"][i]["operations"][o]
structural = [
    ("S01-stored-path", "'path' was unexpected", E, lambda d: d.__setitem__("path", "native/eval")),
    ("S02-stored-parent", "'parent' was unexpected", E, lambda d: d.__setitem__("parent", "archkeel")),
    ("S03-public-is-derived", "'public' was unexpected", E, lambda d: d.__setitem__("public", ["native.archkeel_eval:decide_reach"])),
    ("S04-packages-are-derived", "'packages' was unexpected", E, lambda d: d.__setitem__("packages", ["native.archkeel_eval"])),
    ("S05-decided-by-is-no-proof", "'decided_by' was unexpected", E, lambda d: d.__setitem__("decided_by", "architect")),
    ("S06-missing-id", "'id' is a required property", E, lambda d: d.pop("id")),
    ("S07-wrong-marker", "is not one of", E, lambda d: d.__setitem__("schema", "archkeel-contract-4")),
    ("S08-id-not-a-slug", "does not match", E, lambda d: d.__setitem__("id", "Eval")),
    ("S09-rules-only-in-root", "'rules' was unexpected", E, lambda d: d.__setitem__("rules", [])),
    ("S10-interface-without-operation", "should be non-empty", E, lambda d: d["provides"][0].__setitem__("operations", [])),
    ("S11-type-written-as-source-text", "is not valid under any of the given schemas", E, lambda d: op_(d, 1, 1)["parameters"][1].__setitem__("type", "Option<&ModelTree>")),
    ("S12-unknown-type-form", "is not valid under any of the given schemas", E, lambda d: op_(d, 1, 2)["parameters"][0].__setitem__("type", {"set": "contract.rule"})),
    ("S13-observed-id-in-a-type", "is not valid under any of the given schemas", E, lambda d: op_(d, 0, 2)["parameters"][0].__setitem__("type", {"optional": "contract.contract", "definition_id": "a" * 64})),
    ("S14-tuple-of-one", "is too short", E, lambda d: op_(d, 1, 0)["parameters"][1].__setitem__("type", {"tuple": ["text"]})),
    ("S15-binding-with-path", "'path' was unexpected", E, lambda d: op_(d, 0, 2)["binding"].__setitem__("path", "native/eval/src/premises.rs")),
    ("S16-binding-is-a-definition-path", "does not match", E, lambda d: op_(d, 0, 2)["binding"].__setitem__("name", "native.archkeel_eval.premises.decide_reach")),
    ("S17-binding-with-source-text", "'text' was unexpected", E, lambda d: op_(d, 0, 2)["binding"].__setitem__("text", "pub fn decide_reach(…)")),
    ("S18-enumeration-with-fields", "is not valid under any of the given schemas", E, lambda d: next(t for t in d["types"] if t["kind"] == "enumeration").__setitem__("fields", [{"name": "x", "type": "bool"}])),
    ("S19-record-without-fields", "is not valid under any of the given schemas", E, lambda d: next(t for t in d["types"] if t["kind"] == "record").pop("fields")),
    ("S20-through-bare-name", "does not match", C, lambda d: d["requires"][0].__setitem__("through", ["verify"])),
    ("S21-need-carries-a-grant-field", "'through' was unexpected", C, lambda d: d["required_interfaces"][0].__setitem__("through", ["verification.verify"])),
    ("S22-presentation-with-a-relation", "'requires' was unexpected", C, lambda d: d["presentation"].__setitem__("requires", [])),
    ("S23-scan-root-escapes", "does not match", E, lambda d: d.__setitem__("scan", {"language": "rust", "roots": ["../x"], "namespace": "native"})),
    ("S24-rule-with-decided-by", "'decided_by' was unexpected", ".archkeel.json", lambda d: d["rules"][0].__setitem__("decided_by", "architect")),
]
semantic = [
    ("M01-duplicate-operation-id", "S1", E, lambda d: d["provides"][0]["operations"].append(copy.deepcopy(op_(d, 0, 2)))),
    ("M02-through-names-no-operation", "S3", C, lambda d: d["requires"][0].__setitem__("through", ["verification.no-such-operation"])),
    ("M03-need-without-grant", "S5", R, lambda d: d.__setitem__("requires", [])),
    ("M04-need-not-covered-by-through", "S5", R, lambda d: d["requires"][0].__setitem__("through", ["verification.decide-system"])),
    ("M05-need-names-no-operation", "S4", C, lambda d: d["required_interfaces"][0]["operations"].append("no-such-operation")),
    ("M06-type-name-not-declared", "S6", M, lambda d: d.__setitem__("types", [t for t in d["types"] if t["id"] != "reason"])),
    ("M07-error-repeats-the-result", "S7", E, lambda d: op_(d, 0, 0).__setitem__("errors", ["run-gap"])),
    ("M08-type-of-another-component-without-grant", "S8", E, lambda d: d.__setitem__("requires", [r for r in d["requires"] if r["component"] != "model"])),
    ("M09-binding-outside-the-owner", "S9", E, lambda d: op_(d, 0, 2)["binding"].__setitem__("name", "native.archkeel_core:decide_reach")),
    ("M10-requires-unknown-component", "S2", C, lambda d: d["requires"].append({"component": "nosuch", "rationale": "x"})),
    ("M11-self-require", "S2", E, lambda d: d["requires"].append({"component": "eval", "rationale": "x"})),
    ("M12-position-of-unknown-component", "S10", C, lambda d: d["presentation"]["positions"].append({"id": "ghost", "x": 1, "y": 1})),
    ("M13-builtin-name-as-type-id", "S12", M, lambda d: d.__setitem__("types", d["types"] + [{"kind": "opaque", "id": "text", "name": "Text"}])),
    ("M14-signature-not-declared", "S11", E, lambda d: (op_(d, 0, 2).pop("parameters"), op_(d, 0, 2).pop("returns"))),
]


def _flat(e):
    """The error and every error below it (anyOf / oneOf keep the specific cause in `context`)."""
    yield e
    for c in e.context:
        yield from _flat(c)


def structural_test(nodes):
    return [(p, f"{list(x.absolute_path)} {x.message}") for p, (entry, doc) in nodes.items() for e in V[entry].iter_errors(doc) for x in _flat(e)]


def semantic_test(nodes):
    return semantic_check.check({p: d for p, (_, d) in nodes.items()}, repo=REPO, namespace=NS)


def rust(nodes_dir, entry_of):
    exe = os.environ.get("GRAMMAR_CHECK")
    if not exe:
        return None
    res = {}
    for kind in ("root", "child"):
        files = [f for f, e in entry_of.items() if e == kind]
        if files:
            for line in subprocess.check_output([exe, "check", kind] + files, text=True).splitlines():
                f, r = line.split("\t")
                res[f] = r
    return res


results = {"valid": {}, "structural": [], "semantic": [], "authorized_names": {"unbound": unbound}}
for p, (_, d) in VALID.items():
    wr("examples/minimal/valid", p, d)
vs, vm = structural_test(VALID), semantic_test(VALID)
results["valid"] = {"structural_errors": len(vs), "semantic_errors": [x for x in vm if x[0] == "ERROR"], "unsupported": [x for x in vm if x[0] == "UNSUPPORTED"],
                    "bytes": {p: (OUT / "examples/minimal/valid" / p).stat().st_size for p in VALID}}
for id, token, path, mut in structural:
    nodes = copy.deepcopy(VALID)
    mut(nodes[path][1])
    wr(f"examples/minimal/violations/{id}", path, nodes[path][1])
    errs = structural_test(nodes)
    results["structural"].append({"id": id, "expected": token, "structural_fails": bool(errs), "for_stated_reason": any(token in m for _, m in errs),
                                  "first": errs[0][1][:110] if errs else ""})
for id, code, path, mut in semantic:
    nodes = copy.deepcopy(VALID)
    mut(nodes[path][1])
    wr(f"examples/minimal/violations/{id}", path, nodes[path][1])
    st = structural_test(nodes)
    new = [x for x in semantic_test(nodes) if x not in vm]
    results["semantic"].append({"id": id, "expected": code, "structural_passes": not st, "new_findings": bool(new),
                                "for_stated_reason": any(x[1] == code for x in new), "severities": sorted({x[0] for x in new}),
                                "codes": sorted({x[1] for x in new}), "first": (new[0][3][:110] if new else "")})
# Rust serde reading (report only)
entry_of = {}
tmp = OUT / "evidence" / "_rust_tmp"
if os.environ.get("GRAMMAR_CHECK"):
    for p, (e, d) in VALID.items():
        f = tmp / "valid" / p
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(json.dumps(d))
        entry_of[str(f)] = e
    for r in results["structural"]:
        d = OUT / "examples/minimal/violations" / r["id"]
        f = next(d.rglob(".archkeel.json")) if (d / ".archkeel.json").exists() or list(d.rglob(".archkeel.json")) else next(d.glob("*"))
        entry_of[str(f)] = "root" if f.relative_to(d).as_posix() == ".archkeel.json" else "child"
    rr = rust(tmp, entry_of)
    ok_valid = sum(1 for f, v in rr.items() if "/_rust_tmp/valid/" in f and v == "ok")
    viol = {pathlib.Path(f).relative_to(OUT / "examples/minimal/violations").parts[0]: v for f, v in rr.items() if "/violations/" in f}
    results["rust_serde"] = {"valid_ok": ok_valid, "valid_total": len(VALID),
                             "structural_violations_rejected_by_serde": sum(1 for v in viol.values() if v != "ok"),
                             "accepted_by_serde_but_rejected_by_schema": sorted(k for k, v in viol.items() if v == "ok")}
    import shutil
    shutil.rmtree(tmp, ignore_errors=True)
json.dump(results, open(OUT / "examples/minimal/RESULTS.json", "w"), indent=1)
bad = [r for r in results["structural"] if not (r["structural_fails"] and r["for_stated_reason"])] + \
      [r for r in results["semantic"] if not (r["structural_passes"] and r["new_findings"] and r["for_stated_reason"])]
print("valid tree: structural errors", len(vs), "| semantic errors", len(results["valid"]["semantic_errors"]), "| UNSUPPORTED", len(results["valid"]["unsupported"]))
print("structural violations:", len(results["structural"]), "| semantic violations:", len(results["semantic"]), "| not as stated:", len(bad))
print("unbound (no authorized public name):", unbound)
if "rust_serde" in results:
    print("rust serde:", results["rust_serde"])
for b in bad:
    print("  BAD", b)
