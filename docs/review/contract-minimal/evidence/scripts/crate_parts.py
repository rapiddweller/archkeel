import json,collections,os
R="/Users/akell/PycharmProjects/development-v2/archkeel-integration"
m=json.load(open("scripts/flatmap2.json"))
c=json.load(open(R+"/native/architecture-contract.json")); comps={x['id']:x for x in c['components']}
def claims(comp,mod): return mod in comp.get('exact_modules',[]) or any(mod==p or mod.startswith(p+".") for p in comp.get('packages',[]))
per=collections.defaultdict(lambda: collections.defaultdict(list))   # crate dir -> comp -> files
for mod,f in m['modfile'].items():
    d=f.split("/")[1]
    ow=[x for x,v in comps.items() if claims(v,mod)][0]
    per[d][ow].append(f)
tot=0
print("crate | parts | files(prod, reached) | subdirs of src holding prod files | parts that are a whole subtree")
for d in sorted(per):
    parts=per[d]; files=[f for v in parts.values() for f in v]
    subdirs=sorted({os.path.dirname(f) for f in files})
    # a part is "directory-expressible" if every file of it is under a dir that only holds files of that part
    dirowners=collections.defaultdict(set)
    for p,v in parts.items():
        for f in v: dirowners[os.path.dirname(f)].add(p)
    expr=[p for p,v in parts.items() if all(len(dirowners[os.path.dirname(f)])==1 and os.path.dirname(f)!=f"native/{d}/src" for f in v)]
    print(d,len(parts),len(files),len(subdirs),len(expr))
    tot+=len(parts)
print("total parts",tot)
print("components in flat contract with files:",sum(len(v) for v in per.values()),"of",len(comps))
print("without files:",[k for k in comps if not any(k in v for v in per.values())])
json.dump({d:{p:len(v) for p,v in parts.items()} for d,parts in per.items()},open("scripts/crate_parts.json","w"),indent=1)
