"""Targeted counter-examples for directory ownership and file safety. Core contract_v2, prebuilt binary."""
import json, copy, pathlib, sys, tempfile, shutil, subprocess, os
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
EX=pathlib.Path(__file__).resolve().parent.parent.parent/"examples/today-accepted"
base={str(p.relative_to(EX)):json.load(open(p)) for p in EX.rglob(".archkeel.json")}
def go(label,files,after=None):
    b=str(pathlib.Path(tempfile.mkdtemp(prefix="b6-")).resolve())
    try:
        harness.write_tree(b,files)
        if after: after(b)
        d=harness.core(b)
        v="completed" if d["outcome"]=="completed" else "refused: "+"; ".join(f"[{i['kind']}] {i['path']}: {i['message']}" for i in d["issues"])
    finally: shutil.rmtree(b,ignore_errors=True)
    print(f"- {label}\n    core   : {v}")
def mod(p,fn): t=copy.deepcopy(base); fn(t[p]); return t
EV="native/eval/.archkeel.json"
go("T0 baseline (real-repo shape: root, native/eval, native/core, native/model; native/ has no node)",base)
def t1():
    t=copy.deepcopy(base)
    t[EV]["id"]="evaluator"
    for r in t[".archkeel.json"]["declarations"]["uml"]["relationships"]:
        for k in("source_id","target_id"):
            if r[k]=="eval": r[k]="evaluator"
    t["native/core/.archkeel.json"]["requires"][0]["component"]="evaluator"
    return t
go("T1 id differs from folder name (folder native/eval, id `evaluator`, all references updated)",t1())
go("T2 technical subdirectory without node under a component (native/eval/src/x/ exists, no node)",base,lambda b:(pathlib.Path(b,"native/eval/src/x").mkdir(parents=True),pathlib.Path(b,"native/eval/src/x/a.rs").write_text("")))
def sym_file(b):
    os.makedirs(f"{b}/_outside",exist_ok=True); shutil.move(f"{b}/{EV}",f"{b}/_outside/eval.json"); os.symlink(f"{b}/_outside/eval.json",f"{b}/{EV}")
go("T3 `.archkeel.json` is a symlink to a file in the same repo (other folder)",base,sym_file)
def sym_out(b):
    t=tempfile.mkdtemp(prefix="o-"); shutil.copy(f"{b}/{EV}",f"{t}/eval.json"); os.remove(f"{b}/{EV}"); os.symlink(f"{t}/eval.json",f"{b}/{EV}")
go("T4 `.archkeel.json` is a symlink to a file OUTSIDE the repository",base,sym_out)
def sym_dir(b):
    t=tempfile.mkdtemp(prefix="d-"); shutil.copytree(f"{b}/native/model",f"{t}/model"); shutil.rmtree(f"{b}/native/model"); os.symlink(f"{t}/model",f"{b}/native/model")
go("T5 component folder is a symlink to a directory OUTSIDE the repository",base,sym_dir)
go("T6 scan.roots escapes with `..` (`scan` in a leaf)",mod(EV,lambda n:n.__setitem__("scan",{"language":"rust","roots":["../../../etc"],"namespace":"x"})))
go("T7 scan.roots is absolute (`/etc`)",mod(EV,lambda n:n.__setitem__("scan",{"language":"rust","roots":["/etc"],"namespace":"x"})))
go("T8 two components claim the same scan root",mod(EV,lambda n:n.__setitem__("scan",{"language":"rust","roots":["native/core"],"namespace":"x"})))
go("T9 `through` names an operation that no interface declares",mod("native/core/.archkeel.json",lambda n:n["requires"][0].__setitem__("through",["does_not_exist"])))
go("T10 root node missing (only children)",{k:v for k,v in base.items() if k!=".archkeel.json"})
def not_git(b): shutil.rmtree(f"{b}/.git")
go("T11 the repository root is not a Git repository",base,not_git)
