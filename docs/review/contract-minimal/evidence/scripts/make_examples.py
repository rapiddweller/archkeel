"""Write the minimal-contract examples for OUR repo (root, eval, core = real caller of eval) and run Core contract_v2 on each variant."""
import json, copy, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from harness import run
OUT=pathlib.Path(__file__).resolve().parent.parent.parent/"examples"
S="archkeel-contract-5"; PROV=["native/eval/src/lib.rs"]
def ent(id,kind,qn,resp,**kw):
    d={"id":id,"kind":kind,"qualified_name":qn,"language":"rust","presence":"defined" if False else "planned","responsibilities":[resp],"provenance":PROV}
    d.update(kw); return d
def param(n,a): return {"name":n,"annotation":a,"kind":"positional"}
def method(id,parent,name,params,ret,resp):
    return ent(id,"method",f"native.archkeel_eval.Verification.{name}",resp,parent_id=parent,
        visibility={"kind":"public","basis":"declared"},signature={"parameters":params,"returns":ret})
def ref(src,dst): return {"id":f"{src}-references-{dst}","kind":"references","source_id":src,"target_id":dst,"provenance":PROV}

uml={"schema_version":"1.3.0","entities":[
  ent("verification","interface","native.archkeel_eval.Verification","Decide the verdict of one verification run."),
  method("verification-evaluate","verification","evaluate_verification",
     [param("models","Result<&ModelTree, &Reason>"),param("tree_hold","Option<&Reason>"),param("test_scope","Option<&Reason>"),
      param("uml","Option<(String, &UmlTarget)>"),param("fixed","Option<&FixedRuntimeLoadRule>")],"RunRows","Evaluate each rule of the contract tree."),
  method("verification-decide","verification","decide_run",
     [param("rows","RunRows"),param("models","Result<&ModelTree, &Reason>"),param("contract_gap","bool"),
      param("named_checks","&BTreeMap<String, Reason>"),param("test_scope","Option<&Reason>")],"Result<Evaluated, Option<RunGap>>","Fold the rows of a run into one decision."),
  ent("type-run-rows","class","native.archkeel_eval.RunRows","Hold the outcome rows of one run."),
  ent("type-evaluated","class","native.archkeel_eval.Evaluated","Hold the decided outcomes of one run."),
  ent("type-run-gap","class","native.archkeel_eval.RunGap","Name why a run cannot be proven."),
  ent("type-model-tree","class","native.archkeel_model.ModelTree","Hold the model of each contract of the tree."),
  ent("type-reason","class","native.archkeel_model.Reason","Name why a verdict is held."),
  ],
 "relationships":[
  {"id":"eval-publishes-verification","kind":"publishes","source_id":"eval","target_id":"verification","provenance":PROV},
  ref("verification-evaluate","type-run-rows"),ref("verification-evaluate","type-model-tree"),ref("verification-evaluate","type-reason"),
  ref("verification-decide","type-evaluated"),ref("verification-decide","type-run-rows"),ref("verification-decide","type-run-gap")]}
CALL={"id":"core-calls-evaluate","kind":"calls","source_id":"core","target_id":"verification-evaluate","provenance":PROV}
CALL2={"id":"core-calls-decide","kind":"calls","source_id":"core","target_id":"verification-decide","provenance":PROV}

RULES=[{"id":"REQ-COMPLETE","kind":"complete_requires","rationale":"A component uses another only where requires says so.","provenance":["README.md"],"decided_by":"architect"},
       {"id":"ONLY-PUBLIC","kind":"interface_boundary","rationale":"A component is used only through its public interfaces.","provenance":["README.md"],"decided_by":"architect"},
       {"id":"NO-CYCLES","kind":"no_component_cycles","rationale":"Components stay acyclic.","provenance":["README.md"],"decided_by":"architect"}]
def node(id,resp,forb,**kw):
    d={"schema":S,"id":id,"responsibilities":resp,"forbidden_responsibilities":forb}; d.update(kw); return d
def tree(root_extra=None,eval_extra=None,core_extra=None,legacy=True,uml_edges=True):
    u=copy.deepcopy(uml)
    if uml_edges: u["relationships"]+= [CALL,CALL2]
    root=node("archkeel",["Check the architecture of a repository for coding agents."],[],rules=RULES,declarations={"uml":u})
    ev=node("eval",["Decide the verdict of each rule of a model."],["Reconstruct source facts."],
        requires=[{"component":"model","rationale":"Read the model of a contract tree.","through":["ModelTree"]}])
    co=node("core",["Run one request: scan, model, evaluate, report."],["Decide a verdict."],
        requires=[{"component":"eval","rationale":"Request the verdict of a run.","through":["evaluate_verification","decide_run"]},
                  {"component":"model","rationale":"Build the model of the run.","through":["ModelTree"]}])
    mo=node("model",["Assign ownership and derive the observed topology."],[])
    for d,e in((root,root_extra),(ev,eval_extra),(co,core_extra)):
        if e: d.update(e)
    return {".archkeel.json":root,"native/eval/.archkeel.json":ev,"native/core/.archkeel.json":co,"native/model/.archkeel.json":mo}
variants={}
variants["today-accepted"]=tree()
variants["today-accepted-no-calls-edge"]=tree(uml_edges=False)
# approved extensions (shape = HYPOTHESIS from the held contract-ext worktree)
ev_decl={"declarations":{"uml":{"schema_version":"1.3.0","entities":[],"relationships":[]}}}
variants["ext-child-declarations"]=tree(eval_extra=ev_decl)
variants["ext-required-interfaces"]=tree(uml_edges=False,core_extra={"required_interfaces":[{"provider":"eval","interface":"verification","operations":["verification-evaluate","verification-decide"],"rationale":"Request the verdict of a run."}]})
variants["ext-presentation"]=tree(core_extra={"presentation":{"positions":[{"id":"core","x":120,"y":80}]}})
# today: free text accepted where a declared reference is wanted
variants["bad-through-unknown-operation"]=tree(core_extra={"requires":[{"component":"eval","rationale":"x","through":["no_such_operation"]}]})
variants["bad-requires-unknown-component"]=tree(core_extra={"requires":[{"component":"nosuch","rationale":"x"}]})
res={}
for name,files in variants.items():
    (OUT/name).mkdir(parents=True,exist_ok=True)
    for rel,doc in files.items():
        p=OUT/name/rel; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(json.dumps(doc,indent=2)+"\n")
    d,sch=run(files)
    res[name]=("completed" if d["outcome"]=="completed" else "refused: "+"; ".join(f"[{i['kind']}] {i['path']}: {i['message']}" for i in d["issues"]), sch[0] if sch else "schema accepts")
    print(name,"\n   core  :",res[name][0],"\n   schema:",res[name][1])
json.dump(res,open(OUT/"PROOF.json","w"),indent=1)
