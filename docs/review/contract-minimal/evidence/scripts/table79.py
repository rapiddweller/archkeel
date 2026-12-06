import re,glob,json,collections
E_="/private/var/folders/sn/ws6fv3bj5tv3gz79ycxkprk00000gn/T/opencode/react-studio/contract-review/evidence/"
rows=[]
for f in sorted(glob.glob(E_+"battery[1-5].out")):
    txt=open(f).read().split("\n- ")
    for blk in txt:
        blk=blk.strip()
        if not blk: continue
        blk=blk[2:] if blk.startswith("- ") else blk
        lines=blk.split("\n")
        label=lines[0].strip()
        core=next((l for l in lines if l.strip().startswith("core")),"")
        sch=next((l for l in lines if l.strip().startswith("schema")),"")
        cv=core.split(":",1)[1].strip() if ":" in core else core
        sv=sch.split(":",1)[1].strip() if ":" in sch else sch
        m=re.search(r"refused: \[(\w+)\]",cv)
        rows.append(dict(file=f[-12:-4],label=label,core_ok=cv.startswith("completed"),kind=m.group(1) if m else None,core=cv,schema_ok=sv.startswith("accepts"),schema=sv))
print(len(rows))
cls=collections.Counter()
for r in rows:
    if r['core_ok'] and r['schema_ok']: r['cls']='both accept'
    elif (not r['core_ok']) and (not r['schema_ok']): r['cls']='STRUCTURAL: both reject'
    elif (not r['core_ok']) and r['schema_ok']: r['cls']='SEMANTIC/UNSCHEMAED: only Core rejects'
    else: r['cls']='!! schema rejects what Core accepts'
    cls[r['cls']]+=1
print(cls)
json.dump(rows,open("scripts/table79.json","w"),indent=1)
for r in rows:
    print(r['file'],'|',r['label'][:70],'|',r['cls'][:12],'|',r['kind'])
