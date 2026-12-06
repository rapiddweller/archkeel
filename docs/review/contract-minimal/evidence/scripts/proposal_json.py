"""Print the slice files compactly for PROPOSAL-FOR-APPROVAL.md. usage: python proposal_json.py <contract dir> <tree> <relative file> [width]"""
import json, pathlib, sys
D = pathlib.Path(sys.argv[1]); doc = json.load(open(D / "examples" / sys.argv[2] / "valid" / sys.argv[3])); W = int(sys.argv[4]) if len(sys.argv) > 4 else 150
def compact(o, indent=0, width=W):
    one = json.dumps(o, ensure_ascii=False)
    if len(one) + indent <= width or not isinstance(o, (dict, list)): return one
    pad = " " * (indent + 1)
    if isinstance(o, dict): return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {compact(v, indent + 1, width)}" for k, v in o.items()) + "}"
    return "[" + (",\n" + pad).join(compact(v, indent + 1, width) for v in o) + "]"
print(compact(doc))
