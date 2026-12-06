import re, pathlib, json, sys
N = pathlib.Path("/Users/akell/PycharmProjects/development-v2/archkeel-integration/native")
rep = [p for p in (N/"report/src").rglob("*.rs") if not p.name.endswith("_tests.rs") and "tests" not in p.parts]
ev = [p for p in (N/"eval/src").rglob("*.rs") if not p.name.endswith("_tests.rs")]
txt = {p: p.read_text() for p in rep}
names = {}
for p, t in txt.items():
    for m in re.finditer(r"archkeel_eval::(\{[^}]*\}|\w+)", t, re.S):
        body = m.group(1)
        for n in re.findall(r"\b[A-Za-z_]\w*\b", body if body.startswith("{") else body):
            if n not in ("self", "as", "pub"):
                names.setdefault(n, set()).add(p.relative_to(N).as_posix())
evsrc = {p: p.read_text() for p in ev}
def definition(n):
    for p, t in evsrc.items():
        m = re.search(rf"^\s*pub(?:\([^)]*\))?\s+(struct|enum|fn|trait|type|const|static)\s+{n}\b", t, re.M)
        if m: return m.group(1), p.relative_to(N).as_posix(), t[:m.start()].count("\n")+1, t, m
    return None
out = []
for n in sorted(names):
    d = definition(n)
    if not d: out.append({"name": n, "kind": "?", "files": sorted(names[n])}); continue
    kind, f, line, t, m = d
    rec = {"name": n, "kind": kind, "defined": f"{f}:{line}", "files": sorted(names[n])}
    if kind == "struct":
        body = t[m.end():m.end()+3000]
        if body.lstrip().startswith("{"):
            blk = body[body.index("{")+1: body.index("\n}")] if "\n}" in body else body
            rec["pub_fields"] = re.findall(r"^\s*pub\s+(\w+)\s*:", blk, re.M)
        else: rec["tuple_or_unit"] = True
    if kind == "enum":
        body = t[m.end():m.end()+4000]; blk = body[:body.index("\n}")] if "\n}" in body else body
        rec["variants"] = re.findall(r"^\s{4}([A-Z]\w*)\b", blk, re.M)
    # reads in report
    reads = []
    for p, tt in txt.items():
        for i, l in enumerate(tt.splitlines(), 1):
            s = l.strip()
            if s.startswith("//"): continue
            if kind == "struct":
                for fld in rec.get("pub_fields", []):
                    if re.search(rf"\.{fld}\b", l): reads.append((f"{p.relative_to(N).as_posix()}:{i}", f".{fld}"))
                if re.search(rf"\b{n}\s*\{{", l) and "use " not in l and "struct" not in l: reads.append((f"{p.relative_to(N).as_posix()}:{i}", "pattern/literal"))
            if kind == "enum":
                if re.search(rf"\b{n}::\w+", l) and not s.startswith("use "): reads.append((f"{p.relative_to(N).as_posix()}:{i}", "variant"))
    rec["reads"] = reads[:6]; rec["read_count"] = len(reads)
    out.append(rec)
json.dump(out, open(sys.argv[1], "w"), indent=1)  # usage: python report_reads.py <out.json>; edit N to the integration checkout
for r in out: print(f"{r['name']:24} {r['kind']:7} reads={r.get('read_count','-'):>3} {r.get('defined','')}  {r.get('reads',[])[:2]}")
print(len(out))
