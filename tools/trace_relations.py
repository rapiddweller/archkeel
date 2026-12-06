"""Trace the relations of the system view of one Explorer snapshot. Usage: trace_relations.py SNAPSHOT.sqlite3 ROOT"""
import json, sqlite3, sys, collections
from pathlib import Path
from archkeel.explorer_queries import query

db_path, root = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
FACETS = {"structure": [], "declared": ["requires"], "imports": ["import", "import_site"],
          "calls": ["call", "source_call"], "interfaces": ["interface"]}  # facets of studio/src/app/workspace-state.ts:7
page = query(db_path, root, "map", {"parent": "system", "view": "components", "limit": 200})
edges = page["edges"]
print("snapshot", db_path.stem[:8], "| items", [(i["id"], i["kind"]) for i in page["items"]], "| groups", len(page["groups"]), "stubs", len(page["stubs"]))
print("map edge rows", len(edges), "= edge_total", page["edge_total"], "| scope_counts", json.dumps(page["scope_counts"]))
sc = page["scope_counts"]
print("underlying", sum(v["underlying"] for v in sc.values()), "not drawn (publisher)", sum(v["not_drawn"] for v in sc.values()),
      "outside scope", sc["boundary"]["underlying"] + sc["external"]["underlying"] + sc["untargeted"]["underlying"])
ids = {i["id"] for i in page["items"]} | {i["id"] for i in page["groups"]}
print("facet | drawn(rows) | otherFacet(rows) | publisher-not-drawn(rows) | missingEndpoint(rows)   [selectRelations, studio/src/whiteboard/relations.ts:12]")
for name, kinds in FACETS.items():
    d = o = p = m = 0
    for e in edges:
        if e["kind"] not in kinds: o += 1
        elif e["drawn"] is not True: p += 1
        elif e["target"] is None or e["source"] not in ids or e["target"] not in ids: m += 1
        else: d += 1
    print(f"{name:10} {d:4} {o:4} {p:4} {m:4}")
def w(e): return e.get("count") if e.get("count") is not None else 1
cls = collections.defaultdict(lambda: [0, 0])
for e in edges:
    t = e["target"]
    tt = "no target" if t is None else "open_module" if t.startswith("open_module:") else "self" if t == e["source"] else "cross-part"
    k = (e["scope_class"], e["kind"], e["resolution"], tt, e["drawn"])
    cls[k][0] += 1; cls[k][1] += w(e)
print("scope_class | kind | resolution | target | drawn | rows | weight")
for k, (r, wt) in sorted(cls.items(), key=lambda x: str(x[0])): print(*k, r, wt, sep=" | ")
c = sqlite3.connect(f"{db_path.as_uri()}?mode=ro", uri=True)
print("raw relation rows by kind / source kind / status -> rows, weight")
for row in c.execute("select r.kind, s.kind, coalesce(json_extract(r.body,'$.resolution'),'-'), count(*), sum(coalesce(json_extract(r.body,'$.count'),1)) from relation r left join element s on s.id=r.source group by 1,2,3 order by 1,2,3"): print(*row, sep=" | ")
raw = c.execute("select sum(coalesce(json_extract(body,'$.count'),1)) from relation").fetchone()[0]
print("raw weight total", raw)
print("elements at system level:", c.execute("select kind,count(*) from element where parent='system' group by 1").fetchall())
cov = json.loads(c.execute("select coverage from analysis").fetchone()[0])
print("coverage.total", json.dumps(cov["total"]))
for p in cov.get("parts", []): print("part", p.get("part"), p.get("language"), "files", p.get("files_indexed"), "with_calls", p.get("files_with_calls"), "calls", (p.get("facts") or {}).get("calls"))
print("coverage.complete", cov.get("complete"), "gaps", len(cov.get("gaps", [])))
for g in cov.get("gaps", [])[:3]: print(" gap:", g[:200])
print("gap table rows", c.execute("select count(*) from gap").fetchone()[0], c.execute("select kind,count(*) from gap group by 1").fetchall()[:8])
