"""Resolve Rust module names by walking `mod x;` and `#[path]` from each crate root (regex, approximate). Read-only."""
import json, re, os, collections, subprocess
R="/Users/akell/PycharmProjects/development-v2/archkeel-integration"
c=json.load(open(R+"/native/architecture-contract.json")); comps=c['components']
files=set(subprocess.check_output(["git","ls-files","native"],cwd=R,text=True).split("\n"))
MOD=re.compile(r'((?:\s*#\[[^\]]*\]\s*)*)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_0-9]+)\s*;',re.M)
PATH=re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
modfile={}   # module -> file
def walk(modname,f,dirbase):
    if f in modfile.values() and modname in modfile: return
    modfile[modname]=f
    try: txt=open(f"{R}/{f}").read()
    except: return
    for attrs,name in MOD.findall(txt):
        if "cfg(test)" in attrs.replace(" ",""): continue
        pm=PATH.search(attrs)
        if pm: cand=os.path.normpath(os.path.join(os.path.dirname(f),pm.group(1)))
        else:
            cands=[os.path.join(dirbase,name+".rs"),os.path.join(dirbase,name,"mod.rs")]
            cand=next((x for x in cands if x in files),None)
        if not cand or cand not in files: continue
        nd = os.path.join(dirbase,name) if not pm else os.path.join(os.path.dirname(cand),os.path.basename(cand)[:-3])
        walk(modname+"."+name,cand,nd)
for d in sorted(os.listdir(R+"/native")):
    t=f"{R}/native/{d}/Cargo.toml"
    if not os.path.exists(t): continue
    n=re.search(r'^name\s*=\s*"([^"]+)"',open(t).read(),re.M).group(1).replace('-','_')
    ns="native."+n
    for root in("lib.rs","main.rs"):
        f=f"native/{d}/src/{root}"
        if f in files: walk(ns,f,f"native/{d}/src")
def claims(comp,m):
    return m in comp.get('exact_modules',[]) or any(m==p or m.startswith(p+".") for p in comp.get('packages',[]))
cnt=collections.Counter(); un=[]
for m,f in modfile.items():
    ow=[x['id'] for x in comps if claims(x,m)]
    if len(ow)==1: cnt[ow[0]]+=1
    else: un.append((m,f,ow))
json.dump({"modfile":modfile,"count":cnt},open("scripts/flatmap2.json","w"))
allprod=[f for f in files if f.endswith(".rs") and f.split("/")[2:3]==["src"] and not f.endswith("_tests.rs")]
seen=set(modfile.values())
print("modules resolved",len(modfile),"owned",sum(cnt.values()),"unowned",len(un))
for u in un[:20]: print(u)
print("non-test src files not reached by walk:",len([f for f in allprod if f not in seen]))
print([f for f in allprod if f not in seen][:15])
