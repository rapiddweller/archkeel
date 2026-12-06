"""Generate the examples of marker 6 and run THREE readers on each: the structural schema (jsonschema), the semantic reference model, and the Rust reader.
Trees: `minimal` = Root, Core, Eval (the CURRENT Eval API of a2deb2e0b), Report + owners of the exchanged types; `studio` = Studio, its interface, the shared placement.
Each violation names the field and the schema keyword that must fire (not a generic message).
usage: python3 make_minimal_v6.py <contract dir>      env GRAMMAR_CHECK = reader binary"""
import copy, json, os, pathlib, re, shutil, subprocess, sys
OUT = pathlib.Path(sys.argv[1])
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import semantic_check
from jsonschema import Draft202012Validator
SCHEMA = json.load(open(OUT / "contract.schema.json"))
base = {k: v for k, v in SCHEMA.items() if k != "$ref"}
V = {k: Draft202012Validator({**base, "$ref": f"#/$defs/{n}"}) for k, n in (("root", "RootNode"), ("child", "ChildNode"), ("layout", "LayoutFile"))}
S = "archkeel-contract-6"


# ---- builders ----
def P(name, t): return {"name": name, "type": t}
L = lambda x: {"list": x}
O = lambda x: {"optional": x}
M = lambda k, v: {"map": [k, v]}
R = lambda a, b: {"result": [a, b]}
T = lambda *xs: {"tuple": list(xs)}
def op(name, params=None, returns=None, **kw):
    d = {"name": name}; d.update(kw)
    if params is not None:
        d["signature"] = {"parameters": [P(*p) for p in params], "returns": returns}
    return d
def node(id, resp, **kw):
    d = {"schema": S, "id": id, "responsibilities": resp}; d.update(kw); return d
MJ = json.load(open(OUT / "evidence" / "eval-methods.json"))   # methods from the real signatures: evidence/scripts/gen_methods.py
def opq(name, *_methods, **kw):
    d = {"kind": "opaque", "name": name}
    if name in MJ and not kw.pop("plain", False): d["methods"] = copy.deepcopy(MJ[name])
    d.update(kw); return d
def uses(**kw): return [{"type": t, "members": m} for t, m in kw.items()]
def opaque(*names): return [{"kind": "opaque", "name": n} for n in names]
def rec(name, *fields, **kw):
    d = {"kind": "record", "name": name, "fields": [P(*f) for f in fields]}; d.update(kw); return d
def enum(name, *values): return {"kind": "enumeration", "name": name, "values": list(values)}
def val(name, *fields): return {"name": name, "fields": [P(*f) for f in fields]}
def grant(c, why, through=None, uses=None, modules=None):
    d = {"component": c, "rationale": why}
    if through is not None: d["through"] = through
    if modules: d["modules"] = modules
    if uses: d["uses"] = uses
    return d
def need(provider, interface=None, ops=None, why=None, modules=None):
    d = {"provider": provider}
    if interface: d["interface"] = interface
    if ops: d["operations"] = ops
    if modules: d["modules"] = modules
    d["rationale"] = why; return d
HEAD = lambda id, kind, why, **kw: {"id": id, "kind": kind, "rationale": why, "provenance": ["docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md"], "decided_by": "architect", **kw}

# ---- the minimal tree ----
MT = "model.ModelTree"; RS = "model.Reason"
eval_types = (
    [enum("Conformity", "Pass", "ConditionalPass", "Unknown", "Fail"),
     enum("EvidenceOrigin", "Observed", "Declared", "Unspecified"),
     enum("WindowKind", "PairDispatch", "DynamicImport", "Edges", "Modules", "Symbols", "EveryModule", "RuntimeLoad", "All"),
     enum("RunScope", "Complete", val("Open", ("value", RS))),
     enum("RulePremise", val("Declared", ("value", "model.UsedPremise")), val("Approved", ("value", "WindowDecision"))),
     enum("UmlOutcome", "Pass", val("Fail", ("value", L("UmlDiff"))), val("Unknown", ("value", "model.UmlGap")))]
    + [rec("RunRows", ("rules", L(T("model.Model", L("Outcome")))), ("uml", O(T("text", R("UmlResult", RS)))),
         ("builtins", O(T("Inventory", "RuntimeLoad"))), ("approvals", M("integer", "WindowApprovals"))),
       rec("HygieneRows", ("findings", L(T(T("facts.GapKind", "text", "text", "text"), O("text")))), ("unread", L(T("text", "text"))), ("open", O("text"))),
       rec("SystemOutcome", ("status", "Conformity"), ("parts", L("Conformity")), ("scope", O(R("unit", "text")))),
       rec("Shape", ("kind", "contract.RuleKind"), ("direction", "Direction"), ("source", L("text")), ("target", L("text"))),
       rec("Cited", ("possible", "bool"), ("import", "text"), ("source_module", "text"), ("target_module", "text"),
           ("source_component", O("text")), ("target_component", O("text")), ("evidence", L("text"))),
       rec("CycleStep", ("possible", "bool"), ("from", "text"), ("to", "text"), ("from_component", O("text")), ("to_component", O("text")),
           ("imports", L("text")), ("evidence", L("text"))),
       rec("Cyclic", ("id", "text"), ("rule", "text"), ("members", L("text")), ("facts", L("text")), ("evidence", L("text")),
           ("edges", O(L(T("text", "text")))), ("path", L("CycleStep"))),
       rec("Layered", ("id", "text"), ("rule", "text"), ("receipt", "text"), ("evidence", "text"), ("provenance", L("text")),
           ("source_component", "text"), ("target_component", "text"), ("source_layer", "text"), ("target_layer", "text"), ("rationale", "text")),
       rec("Published", ("id", "text"), ("rule", "text"), ("cited", "Cited"), ("name", "text"), ("component", "text")),
       rec("ConstructViolation", ("id", "text"), ("rule", "text"), ("source", "text"), ("owner", "text"), ("construct", "text"), ("facts", L("text")),
           ("evidence", L("text")), ("provenance", L("text")), ("selector", O("contract.ConstructSelector"))),
       rec("OversizedFile", ("id", "text"), ("rule", "text"), ("path", "text"), ("lines", "integer")),
       rec("UnusedItem", ("id", "text"), ("rule", "text"), ("module", "text"), ("name", "text"), ("kind", "text"), ("fact_id", "text"), ("evidence", L("text"))),
       rec("UmlDiff", ("subject", "text"), ("fact", "text"), ("cause", "text"), ("evidence", L("text"))),
       rec("UmlResult", ("comparison", "UmlOutcome"), ("result", "RuleResult")),
       rec("RuntimeLoad", ("decision", "Decision"), ("result", "RuleResult"), ("loads", L("model.FixedRuntimeLoad"))),
       rec("Inventory", ("decision", "Decision"), ("result", "RuleResult"), ("findings", O(L("model.Window"))), ("complete", "bool"), methods=copy.deepcopy(MJ["Inventory"])),
       rec("WindowDecision", ("premise_id", "text"), ("pattern_id", "text")),
       {"kind": "enumeration", "name": "Violation", "methods": copy.deepcopy(MJ["Violation"]), "values": [
           val("FileSize", ("value", "OversizedFile")),
           val("Unassigned", ("id", "text"), ("rule", "text"), ("source", "text"), ("module", "model.ModuleId"), ("name", "text"), ("fact_id", "text"), ("evidence", "text")),
           val("NotAllowedChild", ("id", "text"), ("rule", "text"), ("root", "text"), ("child", "text"), ("allowed", L("text")), ("record", "model.ModuleId"), ("fact_id", "text"), ("evidence", "text")),
           val("OutsideScope", ("id", "text"), ("rule", "text"), ("dependency", "text"), ("cited", "Cited")),
           val("Undeclared", ("id", "text"), ("rule", "text"), ("source", "text"), ("dependency", "text"), ("cited", "Cited")),
           val("Forbidden", ("id", "text"), ("rule", "text"), ("cited", "Cited"), ("symbol", O("text")), ("under_type_checking", "bool"), ("chain", L("CycleStep"))),
           val("Peer", ("id", "text"), ("rule", "text"), ("cited", "Cited"), ("source", "text")),
           val("Unrequired", ("id", "text"), ("rule", "text"), ("cited", "Cited"), ("source_component", "text"), ("target_component", "text"), ("has_grant", "bool"), ("symbol", O("text"))),
           val("OuterLayer", ("value", "Layered")), val("Cycle", ("value", "Cyclic")), val("Construct", ("value", "ConstructViolation")),
           val("PrivateImport", ("id", "text"), ("rule", "text"), ("cited", "Cited"), ("symbol", O("text")), ("source_component", "text"), ("target_component", "text")),
           val("Publication", ("value", "Published")), val("UnusedPublic", ("value", "UnusedItem"))]}]
    + [opq("Evaluated", "into_parts"), opq("Outcome", "rule", "result", "gap", "decision", "violations", "declared_reach", "kind", "unused_allowances"),
       opq("Decision", "reason"), opq("RuleResult", "conformity"), opq("RunOutcome", "status", "pass", "scope", "scope_holds"),
       opq("WindowApprovals", "get", "rejected")] + opaque("RunPass", "RejectedApproval", "RunGap", "Direction", "ApprovalRejection")
    + [rec("VerifyRequest", ("models", R(MT, RS)), ("uml", O(T("text", "model.UmlTarget"))), ("fixed_runtime_load", O("contract.FixedRuntimeLoadRule")),
           ("tree_hold", O(RS)), ("test_scope", O(RS)), ("input_holds", M("text", RS)), ("contract_gap", "bool"), ("allowance_paths", L("text")), lifecycle="planned")])

eval_ = node("eval", ["Decide the verdict of each rule and of the run."], layer="evaluation", requires=[
    grant("model", "Read the model, the scope proof and the reasons (AD-363)."),
    grant("contract", "Read the typed rules of the contract (AD-359)."),
    grant("facts", "Read typed facts (AD-370).")], provides=[
    {"id": "verification", "operations": [
        op("evaluate_verification", [("models", R(MT, RS)), ("tree_hold", O(RS)), ("test_scope", O(RS)), ("uml", O(T("text", "model.UmlTarget"))),
                                     ("fixed", O("contract.FixedRuntimeLoadRule"))], "RunRows"),
        op("decide_run", [("rows", "RunRows"), ("models", R(MT, RS)), ("contract_gap", "bool"), ("named_checks", M("text", RS)), ("test_scope", O(RS))],
           R("Evaluated", O("RunGap"))),
        op("decide_system", [("parts", L(T(O("Conformity"), O(R("unit", "text")))))], "SystemOutcome"),
        op("verify", [("request", "VerifyRequest")], R("Evaluated", O("RunGap")), lifecycle="planned")]},
    {"id": "premises", "operations": [
        op("decide_reach", [("contract", "contract.Contract"), ("facts", "facts.Facts"), ("settings", "model.Settings")], "model.TrojanHorses"),
        op("static_serving", [("contract", "contract.Contract")], O("text"))]},
    {"id": "rules", "operations": [
        op("contract_hygiene", [("contract", "contract.Contract"), ("namespace_and_sdk", T("text", L("text"))), ("tree", O(MT)),
                                ("mounts_and_index", T(L("contract.InsideMount"), O("integer"))), ("documents", O(L(T("text", "text")))),
                                ("compares_baseline", "bool")], "HygieneRows"),
        op("shape", [("contract", "contract.Contract"), ("rule", "contract.Rule")], "Shape"),
        op("rule_window_kinds", [("kind", "contract.RuleKind")], L("WindowKind"))]}], types=eval_types)
core = node("core", ["Run one request: scan, model, evaluate, report."], layer="core", requires=[
    grant("eval", "Ask Eval to decide the run (AD-370).", ["verification.evaluate_verification", "verification.decide_run", "verification.decide_system",
                                                          "premises.decide_reach", "premises.static_serving", "rules.contract_hygiene", "rules.rule_window_kinds"],
          uses=uses(Conformity=["Unknown"], WindowKind=["RuntimeLoad", "All"], RunRows=["rules", "uml"], HygieneRows=["findings", "unread", "open"],
                    SystemOutcome=["status", "parts", "scope"], Outcome=["unused_allowances"])),
    grant("model", "Derive the model of the run (AD-363)."), grant("contract", "Parse the contract bytes (AD-359)."),
    grant("facts", "Link frame locations to evidence (AD-422)."), grant("report", "Write the ruling only through the report (AD-388).", ["ruling.render_ruling"])],
    required_interfaces=[
        need("eval", "verification", ["evaluate_verification", "decide_run", "decide_system"], "The run needs the rule rows, the run decision and the system verdict."),
        need("eval", "premises", ["decide_reach", "static_serving"], "The run needs the reach of the trojan horses and the static serving root."),
        need("eval", "rules", ["contract_hygiene", "rule_window_kinds"], "The run publishes hygiene findings and the windows of each rule kind."),
        need("report", "ruling", ["render_ruling"], "The run writes the ruling through the report.")])
report = node("report", ["Render the ruling and the sections of a run."], layer="report", provides=[
    {"id": "ruling", "operations": [op("render_ruling")]}], requires=[
    grant("eval", "Read the rule rows and violations that Eval decided (AD-359, AD-381).", ["rules.shape"],
          uses=uses(Violation=["id", "FileSize", "Unassigned", "NotAllowedChild", "OutsideScope", "Undeclared", "Forbidden", "Peer", "Unrequired", "OuterLayer", "Cycle",
                               "Construct", "PrivateImport", "Publication", "UnusedPublic"],
                    Cited=["possible", "import", "source_module", "target_module", "source_component", "target_component", "evidence"],
                    CycleStep=["possible", "from", "to", "from_component", "to_component", "imports", "evidence"],
                    Cyclic=["id", "rule", "members", "facts", "evidence", "edges", "path"],
                    Layered=["id", "rule", "receipt", "evidence", "provenance", "source_component", "target_component", "source_layer", "target_layer", "rationale"],
                    Published=["id", "rule", "cited", "name", "component"], ConstructViolation=["id", "source", "construct", "selector"],
                    OversizedFile=["id", "rule", "path", "lines"], UnusedItem=["id", "rule", "module", "name", "kind", "fact_id", "evidence"],
                    UmlDiff=["subject", "fact", "cause", "evidence"], UmlResult=["comparison", "result"], UmlOutcome=["Pass", "Fail", "Unknown"],
                    RuntimeLoad=["decision", "result", "loads"], Inventory=["decision", "result", "findings", "complete", "violations"],
                    WindowDecision=["premise_id", "pattern_id"], RulePremise=["Declared", "Approved"], EvidenceOrigin=["Observed", "Declared", "Unspecified"],
                    RunScope=["Complete", "Open"], Shape=["kind", "direction", "source", "target"], Conformity=["Fail"], RunRows=["rules", "uml", "builtins"],
                    Outcome=["rule", "result", "gap", "decision", "violations", "declared_reach", "kind"], Decision=["reason"], RuleResult=["conformity"],
                    RunOutcome=["status", "pass", "scope", "scope_holds"], Evaluated=["into_parts"], WindowApprovals=["get", "rejected"])),
    grant("model", "Name the model types that the ruling describes (AD-363). A type-only grant: no operation is reachable.", [])],
    required_interfaces=[need("eval", "rules", ["shape"], "The report draws the shape of a rule.")])
model = node("model", ["Assign ownership and derive the observed topology."], layer="model", types=opaque(
    "ModelTree", "Model", "Reason", "UmlTarget", "UmlGap", "UsedPremise", "Settings", "TrojanHorses", "Window", "FixedRuntimeLoad", "ModuleId"))
contract = node("contract", ["Parse and hold the typed contract."], layer="contract", types=opaque(
    "Contract", "FixedRuntimeLoadRule", "InsideMount", "Rule", "RuleKind", "ConstructSelector"))
facts = node("facts", ["Define the typed facts once."], layer="foundation", types=opaque("Facts", "GapKind"))
root = node("archkeel", ["Check the architecture of a repository for coding agents."], scan={"language": "rust", "roots": ["native"], "namespace": "native"},
    rules=[HEAD("REQ-COMPLETE", "complete_requires", "A component uses another only where requires says so."),
           HEAD("ONLY-PUBLIC", "interface_boundary", "A component is used only through its provided interfaces."),
           HEAD("NO-CYCLES", "no_component_cycles", "Components stay acyclic."),
           HEAD("LAYER-ORDER", "layer_order", "A grant points down or stays in its layer.", layers=["foundation", "contract", "model", "evaluation", "report", "core"]),
           HEAD("FILE-SIZE", "file_size", "A file stays readable.", source={"include": ["native/**/*.rs"], "exclude": []}, max_lines=500)],
    declarations={"premises": []})
layout = {"schema": "archkeel-layout-1", "positions": [{"id": "core", "x": 120, "y": 80}, {"id": "eval", "x": 360, "y": 80}, {"id": "report", "x": 600, "y": 80}]}
VALID = {".archkeel.json": ("root", root), "native/eval/.archkeel.json": ("child", eval_), "native/core/.archkeel.json": ("child", core),
         "native/report/.archkeel.json": ("child", report), "native/model/.archkeel.json": ("child", model),
         "native/contract/.archkeel.json": ("child", contract), "native/facts/.archkeel.json": ("child", facts),
         "native/core/.archkeel.layout.json": ("layout", layout)}

# ---- the Studio tree: Studio (TypeScript) -> HTTP -> the Python shell, and Studio -> the shared placement ----
# Two sides, named: `studio-api` = studio/src/studio-api.ts (the browser client); `shell-http` = src/archkeel/cli/core_explorer_http.py (the Python server);
# `shared-query` = src/archkeel/explorer_queries.py. The internal Studio folder `studio/src/shell` is a third thing: `studio-shell`.
PL = "browser.native.report.assets.explorer.report_x2d_placement_x2e_js"
AQ = "archkeel.explorer_queries"
studio_root = node("studio", ["Show the system map and the design of an architecture in the browser."],
    scan={"language": "typescript", "roots": ["studio/src", "native/report/assets/explorer"], "namespace": "studio", "tsconfig": "studio/tsconfig.json"},
    rules=[HEAD("STUDIO-REQ", "complete_requires", "A component uses another only where requires says so."),
           HEAD("STUDIO-ONLY-PUBLIC", "interface_boundary", "A component is used only through its provided interfaces."),
           HEAD("STUDIO-NO-CYCLES", "no_component_cycles", "Components stay acyclic.")])
studio_api = node("studio-api", ["Call the Python shell over HTTP (studio/src/studio-api.ts)."], layer="foundation",
    requires=[grant("shell-http", "Send each Studio query to the Python server.", ["http.api_request"])],
    required_interfaces=[need("shell-http", "http", ["api_request"], "Studio reads every page through GET /api/v1/{operation}.")])
studio_shell = node("studio-shell", ["Compose the architecture tree, the canvas, the inspector and the scope bar (studio/src/shell)."], layer="presentation",
    modules=["studio.studio.src.shell.ArchitectureTree_x2e_tsx", "studio.studio.src.shell.DesignCanvas_x2e_tsx"],
    provides=[{"id": "scope", "operations": [
        {"name": "useDesignScope", "binding": "studio.studio.src.shell.use_x2d_design_x2d_scope_x2e_ts:useDesignScope",
         "signature": {"parameters": [P("workspace", "workspace.Workspace")], "returns": "DesignScope"}}]}],
    types=[{"kind": "opaque", "name": "DesignScope"}],
    requires=[grant("design-interface", "Derive the interface id of a provider.", ["interface.derivedInterfaceId"], modules=["studio.studio.src.design.declared_x2d_interface_x2e_ts"]),
              grant("workspace", "Read the workspace that the scope is built from."),
              grant("report-placement", "Lay out the graph with the Report placement library.", ["layout.layout"])],
    required_interfaces=[need("design-interface", "interface", ["derivedInterfaceId"], "The canvas names the derived interface of a provider."),
                         need("design-interface", modules=["studio.studio.src.design.declared_x2d_interface_x2e_ts"], why="The canvas imports the module object."),
                         need("report-placement", "layout", ["layout"], "The canvas lays out the graph with the shared placement.")])
design_interface = node("design-interface", ["Derive interfaces from declared contracts."], layer="foundation",
    modules=["studio.studio.src.design.declared_x2d_interface_x2e_ts"],
    provides=[{"id": "interface", "operations": [{"name": "derivedInterfaceId", "binding": "studio.studio.src.design.declared_x2d_interface_x2e_ts:derivedInterfaceId",
                                                  "signature": {"parameters": [P("providerId", "text")], "returns": "text"}}]}])
workspace = node("workspace", ["Hold the workspace state of the Studio."], layer="foundation", types=[{"kind": "opaque", "name": "Workspace", "binding": "studio.studio.src.app.contracts_x2e_ts:Workspace"}])
placement = node("report-placement", ["Lay out a graph. Studio and the offline Report use this one library."], layer="foundation",
    provides=[{"id": "layout", "operations": [
        {"name": "layout", "binding": PL + ":layout", "async": True, "signature": {"parameters": [P("graph", "ElkNode")], "returns": "ElkNode"}}]}],
    types=opaque("ElkNode"))
shell_http = node("shell-http", ["Serve the published snapshot to Studio over HTTP (src/archkeel/cli/core_explorer_http.py)."], layer="presentation",
    provides=[{"id": "http", "operations": [
        {"name": "api_request", "async": True, "signature": {"parameters": [P("operation", "text"), P("args", M("text", O("text")))], "returns": R("shared-query.Row", "text")}}]}],
    requires=[grant("shared-query", "Answer one bounded query.", ["query.query"]), grant("explorer-store", "Name the snapshot identity.")],
    required_interfaces=[need("shared-query", "query", ["query"], "Each route calls the shared query.")])
shared_query = node("shared-query", ["Serve one bounded operation against a published database (src/archkeel/explorer_queries.py)."], layer="foundation",
    provides=[{"id": "query", "operations": [
        {"name": "query", "binding": AQ + ":query", "signature": {"parameters": [P("path", "text"), P("root", "text"), P("operation", "text"), P("args", "Row"),
            P("current", O("explorer-store.SnapshotIdentity")), P("map_pages", O("MapScopePages"))], "returns": "Row"}}]}],
    types=[{"kind": "opaque", "name": "Row", "binding": AQ + ":Row"}, {"kind": "opaque", "name": "MapScopePages", "binding": "archkeel.explorer_map:MapScopePages"}],
    requires=[grant("explorer-store", "Name the snapshot identity.")])
explorer_store = node("explorer-store", ["Hold the published snapshot."], layer="foundation",
    types=[{"kind": "opaque", "name": "SnapshotIdentity", "binding": "archkeel.explorer_store:SnapshotIdentity"}])
STUDIO = {".archkeel.json": ("root", studio_root), "studio/src/studio-api/.archkeel.json": ("child", studio_api), "studio/src/shell/.archkeel.json": ("child", studio_shell),
          "studio/src/design/.archkeel.json": ("child", design_interface), "studio/src/app/.archkeel.json": ("child", workspace),
          "native/report/assets/explorer/.archkeel.json": ("child", placement), "src/archkeel/cli/http/.archkeel.json": ("child", shell_http),
          "src/archkeel/query/.archkeel.json": ("child", shared_query), "src/archkeel/store/.archkeel.json": ("child", explorer_store)}

# ---- the two SLICES of PROPOSAL-FOR-APPROVAL.md (validated by the same readers; full files: examples/minimal and examples/studio) ----
sl_contract = node("contract", ["Parse and hold the typed contract."], types=opaque("Contract", "Rule", "RuleKind"))
sl_eval = node("eval", ["Decide the verdict of each rule and of the run."], requires=[grant("contract", "Read the typed rules.")], provides=[
    {"id": "verification", "operations": [op("decide_system", [("parts", L(T(O("Conformity"), O(R("unit", "text")))))], "SystemOutcome"),
                                          op("verify", lifecycle="planned")]},
    {"id": "rules", "operations": [op("shape", [("contract", "contract.Contract"), ("rule", "contract.Rule")], "Shape")]}],
    types=[enum("Conformity", "Pass", "ConditionalPass", "Unknown", "Fail"), rec("SystemOutcome", ("status", "Conformity"), ("parts", L("Conformity")), ("scope", O(R("unit", "text")))),
           rec("Shape", ("kind", "contract.RuleKind"), ("direction", "Direction"), ("source", L("text")), ("target", L("text")))] + [opq("Direction"), opq("Evaluated", plain=True), opq("RunGap")])
sl_core = node("core", ["Run one request."], requires=[grant("eval", "Fold the part verdicts into the system verdict.", ["verification.decide_system"], uses=uses(Conformity=["Unknown"], SystemOutcome=["status"]))],
    required_interfaces=[need("eval", "verification", ["decide_system"], "The run needs the system verdict.")])
sl_report = node("report", ["Render the ruling."], requires=[grant("eval", "Draw the shape of a rule.", ["rules.shape"], uses=uses(Shape=["kind", "direction", "source", "target"])),
                                                            grant("contract", "Name the rule kind of a shape. A type-only grant: no operation is reachable.", [])],
    required_interfaces=[need("eval", "rules", ["shape"], "The report draws the shape of a rule.")])
sl_root = node("archkeel", ["Check the architecture of a repository."], scan={"language": "rust", "roots": ["native"], "namespace": "native"},
    rules=[HEAD("REQ-COMPLETE", "complete_requires", "A component uses another only where requires says so.")])
SLICE = {".archkeel.json": ("root", sl_root), "native/contract/.archkeel.json": ("child", sl_contract), "native/eval/.archkeel.json": ("child", sl_eval),
         "native/core/.archkeel.json": ("child", sl_core), "native/report/.archkeel.json": ("child", sl_report)}
SLICE_STUDIO = STUDIO


def compact(o, indent=0, width=100):
    one = json.dumps(o, ensure_ascii=False)
    if len(one) + indent <= width or not isinstance(o, (dict, list)):
        return one
    pad = " " * (indent + 2)
    if isinstance(o, dict):
        return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {compact(v, indent + 2, width)}" for k, v in o.items()) + "\n" + " " * indent + "}"
    return "[\n" + ",\n".join(pad + compact(v, indent + 2, width) for v in o) + "\n" + " " * indent + "]"


def wr(base_, path, doc):
    p = OUT / base_ / path; p.parent.mkdir(parents=True, exist_ok=True); p.write_text(compact(doc) + "\n")


E_, C, Rp, M_ = "native/eval/.archkeel.json", "native/core/.archkeel.json", "native/report/.archkeel.json", "native/model/.archkeel.json"
RT, LY = ".archkeel.json", "native/core/.archkeel.layout.json"
SH, PLF = "studio/src/shell/.archkeel.json", "native/report/assets/explorer/.archkeel.json"
def opr(d, iface, name): return next(o for i in d["provides"] if i["id"] == iface for o in i["operations"] if o["name"] == name)
def typ(d, name): return next(t for t in d["types"] if t["name"] == name)


# (id, field, keyword, file, mutate, tree)
structural = [
 ("ST01-stored-path", "path", "additionalProperties", E_, lambda d: d.__setitem__("path", "native/eval")),
 ("ST02-stored-parent", "parent", "additionalProperties", E_, lambda d: d.__setitem__("parent", "archkeel")),
 ("ST03-public-is-derived", "public", "additionalProperties", E_, lambda d: d.__setitem__("public", ["native.archkeel_eval:decide_run"])),
 ("ST04-packages-are-derived", "packages", "additionalProperties", E_, lambda d: d.__setitem__("packages", ["native.archkeel_eval"])),
 ("ST05-decided-by-not-in-the-enum", "decided_by", "enum", E_, lambda d: d.__setitem__("decided_by", "intern")),
 ("ST06-missing-id", "id", "required", E_, lambda d: d.pop("id")),
 ("ST07-old-marker", "schema", "enum", E_, lambda d: d.__setitem__("schema", "archkeel-contract-5")),
 ("ST08-id-not-a-slug", "id", "pattern", E_, lambda d: d.__setitem__("id", "Eval")),
 ("ST09-rules-only-in-root", "rules", "additionalProperties", E_, lambda d: d.__setitem__("rules", [])),
 ("ST10-scan-only-in-root", "scan", "additionalProperties", E_, lambda d: d.__setitem__("scan", {"language": "rust", "roots": ["x"], "namespace": "x"})),
 ("ST11-interface-without-operation", "operations", "minItems", E_, lambda d: d["provides"][0].__setitem__("operations", [])),
 ("ST12-type-written-as-source-text", "type", "pattern", E_, lambda d: opr(d, "verification", "evaluate_verification")["signature"]["parameters"][1].__setitem__("type", "Option<&Reason>")),
 ("ST13-unknown-type-form", "set", "additionalProperties", E_, lambda d: opr(d, "rules", "shape")["signature"]["parameters"][0].__setitem__("type", {"set": "contract.Rule"})),
 ("ST14-observed-id-in-a-type", "definition_id", "additionalProperties", E_, lambda d: opr(d, "rules", "shape")["signature"]["parameters"][0].__setitem__("type", {"optional": "contract.Contract", "definition_id": "a" * 64})),
 ("ST15-tuple-of-one", "tuple", "minItems", E_, lambda d: opr(d, "verification", "decide_system")["signature"]["parameters"].__setitem__(0, P("parts", {"tuple": ["text"]}))),
 ("ST16-half-signature", "returns", "required", E_, lambda d: opr(d, "rules", "shape")["signature"].pop("returns")),
 ("ST17-operation-name-not-a-code-name", "name", "pattern", E_, lambda d: opr(d, "rules", "shape").__setitem__("name", "decide-reach")),
 ("ST18-record-without-fields", "fields", "required", E_, lambda d: d["types"].append({"kind": "record", "name": "Gap"})),
 ("ST19-enumeration-value-without-fields", "fields", "minItems", E_, lambda d: d["types"].append({"kind": "enumeration", "name": "Gap", "values": [{"name": "A", "fields": []}]})),
 ("ST20-through-bare-name", "through", "pattern", C, lambda d: d["requires"][0].__setitem__("through", ["decide_run"])),
 ("ST21-through-three-segments", "through", "pattern", C, lambda d: d["requires"][0].__setitem__("through", ["eval.verification.decide_run"])),
 ("ST22-need-carries-a-grant-field", "through", "additionalProperties", C, lambda d: d["required_interfaces"][0].__setitem__("through", ["verification.decide_run"])),
 ("ST23-layout-in-the-node", "presentation", "additionalProperties", C, lambda d: d.__setitem__("presentation", {"positions": []})),
 ("ST24-binding-names-a-module-path", "binding", "pattern", E_, lambda d: opr(d, "rules", "shape").__setitem__("binding", "native.archkeel_eval.sides")),
 ("ST25-duplicate-responsibilities", "responsibilities", "uniqueItems", E_, lambda d: d.__setitem__("responsibilities", ["a b", "a b"])),
 ("ST26-duplicate-through", "through", "uniqueItems", C, lambda d: d["requires"][0].__setitem__("through", ["rules.shape", "rules.shape"])),
 ("ST27-blank-text", "rationale", "pattern", C, lambda d: d["requires"][1].__setitem__("rationale", "  ")),
 ("ST28-scan-root-empty-part", "roots", "pattern", RT, lambda d: d["scan"].__setitem__("roots", ["native/"])),
 ("ST29-rule-without-provenance", "provenance", "required", RT, lambda d: d["rules"][0].pop("provenance")),
 ("ST30-rule-kind-unknown", "kind", "const", RT, lambda d: d["rules"].append({"id": "X", "kind": "no_such_kind", "rationale": "x"})),
 ("ST31-rule-misses-a-field-of-its-kind", "source", "required", RT, lambda d: d["rules"][4].pop("source")),
 ("ST32-layout-with-a-relation", "requires", "additionalProperties", LY, lambda d: d.__setitem__("requires", [])),
 ("ST33-blank-layer", "layer", "pattern", E_, lambda d: d.__setitem__("layer", " ")),
 ("ST34-constant-without-type", "type", "required", M_, lambda d: d.__setitem__("constants", [{"name": "LIMIT"}])),
 ("ST35-module-port-with-colon", "modules", "pattern", M_, lambda d: d.__setitem__("modules", ["a.b:C"])),
 ("ST37-variant-field-without-type", "type", "required", E_, lambda d: typ(d, "RunScope")["values"][1]["fields"][0].pop("type")),
 ("ST38-planned-list-is-gone", "planned", "additionalProperties", E_, lambda d: d.__setitem__("planned", ["native.archkeel_eval:verify"])),
 ("ST39-uses-without-members", "members", "required", Rp, lambda d: d["requires"][0]["uses"][0].pop("members")),
 ("ST40-uses-with-empty-members", "members", "minItems", Rp, lambda d: d["requires"][0]["uses"][0].__setitem__("members", [])),
 ("ST41-async-not-a-boolean", "async", "type", E_, lambda d: opr(d, "rules", "shape").__setitem__("async", "yes")),
 ("ST42-unknown-lifecycle", "lifecycle", "enum", E_, lambda d: opr(d, "rules", "shape").__setitem__("lifecycle", "later")),
 ("ST45-methods-written-as-names", "methods", "type", E_, lambda d: typ(d, "Outcome").__setitem__("methods", ["rule"])),
 ("ST44-member-written-in-the-grant-uses-as-text", "uses", "type", Rp, lambda d: d["requires"][0].__setitem__("uses", ["Shape.kind"])),
 ("ST36-window-approval-field-not-in-declarations", "window_approvals", "additionalProperties", RT, lambda d: d["declarations"].__setitem__("window_approvals", [])),
]
semantic = [
 ("SV01-duplicate-operation-name", "SM1", E_, lambda d: d["provides"][0]["operations"].append(copy.deepcopy(opr(d, "verification", "decide_run")))),
 ("SV02-duplicate-parameter-name", "SM1", E_, lambda d: opr(d, "premises", "decide_reach")["signature"]["parameters"].append(P("facts", "bool"))),
 ("SV03-duplicate-record-field", "SM1", E_, lambda d: typ(d, "Shape")["fields"].append(P("kind", "bool"))),
 ("SV04-through-names-no-operation", "SM3", C, lambda d: d["requires"][0].__setitem__("through", ["verification.no_such_operation"])),
 ("SV05-need-without-grant", "SM5", Rp, lambda d: d.__setitem__("requires", [r for r in d["requires"] if r["component"] != "eval"])),
 ("SV06-need-not-covered-by-through", "SM5", Rp, lambda d: d["requires"][0].__setitem__("through", ["rules.rule_window_kinds"])),
 ("SV07-need-names-no-operation", "SM4", C, lambda d: d["required_interfaces"][0]["operations"].append("no_such_operation")),
 ("SV08-type-name-not-declared", "SM6", M_, lambda d: d.__setitem__("types", [t for t in d["types"] if t["name"] != "Reason"])),
 ("SV09-error-repeats-the-result", "SM7", E_, lambda d: opr(d, "verification", "decide_run").__setitem__("errors", ["RunGap"])),
 ("SV10-type-of-another-component-without-grant", "SM8", E_, lambda d: d.__setitem__("requires", [r for r in d["requires"] if r["component"] != "model"])),
 ("SV11-two-grants-for-one-provider", "SM2", C, lambda d: d["requires"].append({"component": "model", "rationale": "again"})),
 ("SV12-requires-unknown-component", "SM2", C, lambda d: d["requires"].append({"component": "nosuch", "rationale": "x"})),
 ("SV13-self-require", "SM2", E_, lambda d: d["requires"].append({"component": "eval", "rationale": "x"})),
 ("SV14-position-of-unknown-component", "SM9", LY, lambda d: d["positions"].append({"id": "ghost", "x": 1, "y": 1})),
 ("SV15-builtin-name-as-type-name", "SM11", M_, lambda d: d.__setitem__("types", d["types"] + [{"kind": "opaque", "name": "text"}])),
 ("SV21-uses-member-not-declared", "SM15", Rp, lambda d: d["requires"][0]["uses"][4]["members"].append("nope")),
 ("SV22-uses-type-not-in-the-provider", "SM15", Rp, lambda d: d["requires"][0]["uses"].append({"type": "Nowhere", "members": ["a"]})),
 ("SV23-two-uses-entries-for-one-type", "SM15", Rp, lambda d: d["requires"][0]["uses"].append({"type": "Cited", "members": ["import"]})),
 ("SV24-planned-component-claims-a-built-item", "SM17", E_, lambda d: d.__setitem__("lifecycle", "planned")),
 ("SV25-need-names-neither-interface-nor-module", "SM4", C, lambda d: d["required_interfaces"][0].pop("interface")),
 ("SV26-type-only-grant-reaches-an-operation", "SM5", Rp, lambda d: d["requires"][0].__setitem__("through", [])),
 ("SV27-duplicate-method", "SM1", E_, lambda d: typ(d, "Decision")["methods"].append(copy.deepcopy(typ(d, "Decision")["methods"][0]))),
 ("SV28-method-names-an-unknown-type", "SM6", E_, lambda d: typ(d, "Decision")["methods"][0]["signature"].__setitem__("returns", "Nowhere")),
 ("SV16-signature-not-declared", "SM10", E_, lambda d: opr(d, "rules", "shape").pop("signature")),
 ("SV17-layer-not-in-the-rule", "SM12", E_, lambda d: d.__setitem__("layer", "nowhere")),
 ("SV18-two-exports-one-binding", "SM13", E_, lambda d: (opr(d, "rules", "shape").__setitem__("binding", "native.archkeel_eval:decide_run"),
                                                        opr(d, "verification", "decide_run").__setitem__("binding", "native.archkeel_eval:decide_run"))),
 ("SV19-duplicate-enumeration-value", "SM1", E_, lambda d: typ(d, "Conformity")["values"].append("Pass")),
 ("SV20-carrying-value-names-no-type", "SM6", E_, lambda d: typ(d, "RunScope")["values"].__setitem__(1, val("Open", ("value", "Nowhere")))),
]
SHL = "studio/src/shell/.archkeel.json"; HTP = "src/archkeel/cli/http/.archkeel.json"
studio_structural = [
 ("SS01-binding-is-a-module-path", "binding", "pattern", SHL, lambda d: d["types"][0].__setitem__("binding", "studio.studio.src.shell.design_x2d_scope_x2e_ts")),
 ("SS02-duplicate-module-port", "modules", "uniqueItems", SHL, lambda d: d["modules"].append(d["modules"][0])),
 ("SS03-async-not-a-boolean", "async", "type", HTP, lambda d: d["provides"][0]["operations"][0].__setitem__("async", 1)),
]
studio_semantic = [
 ("SU01-placement-without-grant", "SM5", SHL, lambda d: d.__setitem__("requires", [r for r in d["requires"] if r["component"] != "report-placement"])),
 ("SU02-operation-outside-through", "SM5", SHL, lambda d: d["requires"][2].__setitem__("through", ["layout.relayout"])),
 ("SU03-unknown-type-in-a-signature", "SM6", SHL, lambda d: d["provides"][0]["operations"][0]["signature"]["parameters"].__setitem__(0, P("workspace", "workspace.Nowhere"))),
 ("SU04-module-port-bypasses-a-restricted-grant", "SM16", SHL, lambda d: d["requires"][0].pop("modules")),
 ("SU05-grant-lists-a-port-the-provider-does-not-declare", "SM16", SHL, lambda d: d["requires"][0].__setitem__("modules", ["studio.studio.src.design.nowhere_x2e_ts"])),
 ("SU06-http-need-outside-through", "SM5", "src/archkeel/../../studio/src/studio-api/.archkeel.json".replace("src/archkeel/../../", ""), lambda d: d["requires"][0].__setitem__("through", ["http.other"])),
]


def _flat(e):
    yield e
    for c in e.context:
        yield from _flat(c)


def structural_test(nodes):
    res = []
    for p, (entry, doc) in nodes.items():
        for e in V[entry].iter_errors(doc):
            for x in _flat(e):
                path = list(x.absolute_path)
                field = next((q for q in reversed(path) if not isinstance(q, int)), None)
                if x.validator == "required" and isinstance(x.validator_value, list):
                    for r in x.validator_value:
                        if r not in x.instance:
                            res.append((p, r, "required", x.message))
                elif x.validator == "additionalProperties" and "unexpected" in x.message:
                    for key in re.findall(r"'([^']+)'", x.message):
                        res.append((p, key, "additionalProperties", x.message))
                else:
                    res.append((p, field, x.validator, x.message))
    return res


def semantic_test(nodes):
    n = {p: d for p, (e, d) in nodes.items() if e != "layout"}
    l = {p: d for p, (e, d) in nodes.items() if e == "layout"}
    return semantic_check.check(n, l)


def rust(files):
    exe = os.environ.get("GRAMMAR_CHECK")
    if not exe:
        return None
    res = {}
    for kind in ("root", "child", "layout"):
        fs = [f for f, k in files.items() if k == kind]
        if fs:
            for line in subprocess.check_output([exe, "check", kind] + fs, text=True).splitlines():
                f, r = line.split("\t"); res[f] = r
    return res


def run_tree(name, valid, structural_list, semantic_list):
    out = {"structural": [], "semantic": []}
    for p, (_, d) in valid.items():
        wr(f"examples/{name}/valid", p, d)
    vs, vm = structural_test(valid), semantic_test(valid)
    out["valid"] = {"structural_errors": len(vs), "semantic_errors": [x for x in vm if x[0] == "ERROR"], "coverage": [x for x in vm if x[0] == "COVERAGE"],
                    "bytes": {p: (OUT / f"examples/{name}/valid" / p).stat().st_size for p in valid}}
    for id, field, kw, path, mut in structural_list:
        nodes = copy.deepcopy(valid); mut(nodes[path][1]); wr(f"examples/{name}/violations/{id}", path, nodes[path][1])
        errs = structural_test(nodes)
        ok = any(f == field and k == kw for _, f, k, _ in errs)
        out["structural"].append({"id": id, "expected": f"{kw} at {field}", "structural_fails": bool(errs), "for_stated_reason": ok, "first": (f"{errs[0][2]} at {errs[0][1]}" if errs else "")})
    for id, code, path, mut in semantic_list:
        nodes = copy.deepcopy(valid); mut(nodes[path][1]); wr(f"examples/{name}/violations/{id}", path, nodes[path][1])
        st = structural_test(nodes)
        new = [x for x in semantic_test(nodes) if x not in vm]
        out["semantic"].append({"id": id, "expected": code, "structural_passes": not st, "new_findings": bool(new), "for_stated_reason": any(x[1] == code for x in new),
                                "codes": sorted({x[1] for x in new}), "first": (new[0][3][:110] if new else "")})
    if os.environ.get("GRAMMAR_CHECK"):
        tmp = OUT / "evidence" / "_rust_tmp"; files = {}
        for p, (e, d) in valid.items():
            f = tmp / name / p; f.parent.mkdir(parents=True, exist_ok=True); f.write_text(json.dumps(d)); files[str(f)] = e
        for r in out["structural"]:
            d = OUT / f"examples/{name}/violations" / r["id"]
            f = next(d.rglob("*.json")); rel = f.relative_to(d).as_posix()
            files[str(f)] = "root" if rel == ".archkeel.json" else ("layout" if rel.endswith("layout.json") else "child")
        rr = rust(files)
        viol = {pathlib.Path(f).relative_to(OUT / f"examples/{name}/violations").parts[0]: v for f, v in rr.items() if f"/examples/{name}/violations/" in f}
        out["rust_reader"] = {"valid_ok": sum(1 for f, v in rr.items() if f"/_rust_tmp/{name}/" in f and v == "ok"), "valid_total": len(valid),
                              "structural_violations_refused": sum(1 for v in viol.values() if v != "ok"), "structural_violations": len(viol),
                              "accepted_by_reader": sorted(k for k, v in viol.items() if v == "ok")}
        shutil.rmtree(tmp, ignore_errors=True)
    return out


results = {"minimal": run_tree("minimal", VALID, structural, semantic), "studio": run_tree("studio", STUDIO, studio_structural, studio_semantic),
           "slice": run_tree("slice", SLICE, [], []), "slice-studio": run_tree("slice-studio", SLICE_STUDIO, [], [])}
json.dump(results, open(OUT / "examples/RESULTS.json", "w"), indent=1)
for name, r in results.items():
    bad = [x for x in r["structural"] if not (x["structural_fails"] and x["for_stated_reason"])] + [x for x in r["semantic"] if not (x["structural_passes"] and x["new_findings"] and x["for_stated_reason"])]
    print(f"[{name}] valid: structural errors {r['valid']['structural_errors']} | semantic errors {len(r['valid']['semantic_errors'])} | coverage {len(r['valid']['coverage'])} | "
          f"structural violations {len(r['structural'])} | semantic violations {len(r['semantic'])} | not as stated {len(bad)}")
    if "rust_reader" in r:
        print("   rust reader:", r["rust_reader"])
    for b in bad:
        print("   BAD", b)
