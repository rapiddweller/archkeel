"""Markdown from evidence/parity.json (made by parity.py). usage: python parity_table.py <contract dir> [differences|all]"""
import json, pathlib, sys
D = pathlib.Path(sys.argv[1]); mode = sys.argv[2] if len(sys.argv) > 2 else "all"
rows = json.load(open(D / "evidence/parity.json"))
yn = lambda v: "accepts" if v is True else ("refuses" if v is False else str(v))
print("| Case (one field changed in a valid tree) | Today's Core | Schema | Rust reader | Same | Reason |")
print("|---|---|---|---|---|---|")
for r in rows:
    if mode == "differences" and r["equal"] is not False and r["equal"] is not None: continue
    print(f"| `{r['case']}` | {yn(r['today'])} | {yn(r['schema'])} | {yn(r['reader'])} | {'yes' if r['equal'] else ('NO' if r['equal'] is False else '–')} | {r['reason']} |")
