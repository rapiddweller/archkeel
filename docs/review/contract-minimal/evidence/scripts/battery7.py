"""Which optional fields does Core require today? Rule head and UML provenance. Prebuilt Core."""
import json, copy, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import harness
EX=pathlib.Path(__file__).resolve().parent.parent.parent/"examples/today-accepted"
base={str(p.relative_to(EX)):json.load(open(p)) for p in EX.rglob(".archkeel.json")}
def go(label,fn):
    t=copy.deepcopy(base); fn(t)
    d,sch=harness.run(t)
    v="completed" if d["outcome"]=="completed" else "refused: "+"; ".join(f"[{i['kind']}] {i['message']}" for i in d["issues"])
    print(f"- {label}\n    core   : {v}")
R=".archkeel.json"
go("Q1 rule without `decided_by`",lambda t:[r.pop("decided_by") for r in t[R]["rules"]])
go("Q2 rule without `provenance`",lambda t:[r.pop("provenance") for r in t[R]["rules"]])
go("Q3 rule without `rationale`",lambda t:[r.pop("rationale") for r in t[R]["rules"]])
go("Q4 rules empty list",lambda t:t[R].__setitem__("rules",[]))
go("Q5 no `rules` key at all",lambda t:t[R].pop("rules"))
go("Q6 `forbidden_responsibilities` omitted in root",lambda t:t[R].pop("forbidden_responsibilities"))
go("Q7 node without `declarations` (no UML)",lambda t:t[R].pop("declarations"))
go("Q8 `decided_by` on requires entry removed (already absent) + `requires` empty on core",lambda t:t["native/core/.archkeel.json"].__setitem__("requires",[]))
