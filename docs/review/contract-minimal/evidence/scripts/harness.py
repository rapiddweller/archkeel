"""Write a node tree to a temp git repo, run Core contract_v2, and also run the extracted node schema."""
import json, subprocess, tempfile, pathlib, shutil, sys
from jsonschema import Draft202012Validator
S = pathlib.Path(__file__).parent
CORE = "/Users/akell/PycharmProjects/development-v2/archkeel-integration/native/target/release/archkeel-core"
SCHEMA = Draft202012Validator(json.load(open(S/"schema/node.schema.json")))

def write_tree(base, files):
    for rel, doc in files.items():
        p = pathlib.Path(base)/rel; p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(doc if isinstance(doc, str) else json.dumps(doc, indent=2)+"\n")
    (pathlib.Path(base)/"archkeel.toml").write_text('[scan]\nroot = "."\nlanguage = "python"\nroots = ["."]\nnamespace = "x"\n')
    subprocess.run("git init -q . && git add -A && git -c user.email=a@b -c user.name=x commit -qm i", shell=True, cwd=base, check=True)

def core(base):
    req = json.dumps({"protocol":"archkeel-core-scan-2","mode":"contract_v2","root":str(base),"config":"archkeel.toml","discover_root":False})
    out = subprocess.run([CORE,"scan"], input=req.encode(), capture_output=True).stdout.decode().splitlines()
    d = json.loads(out[-1])
    return d

def run(files, keep=None):
    base = str(pathlib.Path(tempfile.mkdtemp(prefix="ctr-")).resolve())
    try:
        write_tree(base, files)
        d = core(base)
        if keep: shutil.copytree(base, keep, dirs_exist_ok=True)
    finally:
        if not keep: shutil.rmtree(base, ignore_errors=True)
    sch = []
    for rel, doc in files.items():
        if rel.endswith(".archkeel.json") and not isinstance(doc, str):
            e = list(SCHEMA.iter_errors(doc))
            if e: sch.append(f"{rel}: {e[0].message[:110]}")
    return d, sch

def show(label, files):
    d, sch = run(files)
    core_v = d["outcome"] if d["outcome"]=="completed" else "refused: "+"; ".join(f"[{i['kind']}] {i['path']}: {i['message']}" for i in d["issues"])
    print(f"- {label}\n    core   : {core_v}\n    schema : {'accepts' if not sch else 'rejects '+sch[0]}")
    return d["outcome"], sch
