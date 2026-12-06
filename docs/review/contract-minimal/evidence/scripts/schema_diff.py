"""Summarize the schema diff between two revisions. usage: python3 schema_diff.py <old schema> <new schema>"""
import json, sys
old, new = (json.load(open(p)) for p in sys.argv[1:3])
od, nd = old["$defs"], new["$defs"]
print("defs removed:", ", ".join(sorted(set(od) - set(nd))))
print("defs added:  ", ", ".join(sorted(set(nd) - set(od))))
print("defs changed:", ", ".join(k for k in sorted(set(od) & set(nd)) if od[k] != nd[k]))
print("semantic rules: old %d, new %d" % (len(old["x-semantic"]), len(new["x-semantic"])))
print("bytes: old %d, new %d" % (len(json.dumps(old, indent=2)), len(json.dumps(new, indent=2))))
