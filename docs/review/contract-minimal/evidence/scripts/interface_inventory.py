"""Deterministic inventory of the Core -> Eval boundary. Read-only. No build.
Sources: `cargo metadata --offline --no-deps`, text of `native/eval/src/lib.rs` (root `pub use`/`pub fn`),
`archkeel_eval::` references in the other crates, signatures and field types by brace matching.
usage: python3 interface_inventory.py <repo root>  > inventory.json"""
import json, re, subprocess, sys, pathlib, collections

R = pathlib.Path(sys.argv[1])
N = R / "native"

# 1. crate edges
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"], cwd=N))
names = {p["name"] for p in meta["packages"]}
edges = {}
for p in meta["packages"]:
    for d in p["dependencies"]:
        if d["name"] == "archkeel-eval":
            edges.setdefault(p["name"], set()).add(d["kind"] or "normal")

# 2. root public surface of eval
lib = (N / "eval/src/lib.rs").read_text()
pub = {}  # name -> (class, gate)
for m in re.finditer(r"pub use [a-z_]+::(\{[^}]*\}|[A-Za-z_]+);", lib):
    body = m.group(1).strip("{}")
    for n in [x.strip() for x in body.split(",") if x.strip()]:
        pub[n] = ["fn" if n[0].islower() else "type", ""]
for m in re.finditer(r"(#\[cfg\(feature = \"test-rule-count\"\)\]\s*)?pub fn ([a-z_0-9]+)", lib):
    pub[m.group(2)] = ["fn", "feature test-rule-count" if m.group(1) else ""]

# 3. references from other crates
refs = collections.defaultdict(lambda: {"prod": set(), "test": set()})
users = collections.defaultdict(lambda: collections.defaultdict(set))  # symbol -> crate -> files(prod)
def is_test_file(p):
    s = str(p)
    return s.endswith("_tests.rs") or "/tests/" in s or "/examples/" in s or s.endswith("/tests.rs")

def test_spans(text):
    """Byte spans of items under #[cfg(test)] or #[cfg(any(test, feature = "harness"))]: to the matching brace or semicolon;
    a struct field or an argument (no item keyword) ends at its comma."""
    spans = []
    for m in re.finditer(r"#\[cfg\((?:test|any\(test[^\]]*\))\)\]", text):
        i = m.end()
        rest = re.sub(r"^(\s*#\[[^\]]*\])*", "", text[i:])
        item = re.match(r"\s*(pub(\([^)]*\))?\s+)?(async\s+|unsafe\s+)*(fn|use|mod|impl|const|static|struct|enum|type|trait)\b", rest)
        depth = 0
        j = i
        opened = False
        while j < len(text):
            ch = text[j]
            if ch in "{([":
                depth += 1
                opened = opened or ch == "{"
            elif ch in "})]":
                depth -= 1
                if depth == 0 and ch == "}" and opened:
                    break
                if depth < 0:
                    break
            elif depth == 0 and (ch == ";" or (ch == "," and not item)):
                break
            j += 1
        spans.append((m.start(), j))
    return spans


for crate_dir in sorted(N.iterdir()):
    if not (crate_dir / "Cargo.toml").exists() or crate_dir.name == "eval":
        continue
    for f in crate_dir.rglob("*.rs"):
        if "/target/" in str(f):
            continue
        text = f.read_text()
        spans = test_spans(text)
        for m in re.finditer(r"archkeel_eval::(\{[^}]*\}|[A-Za-z_][A-Za-z0-9_]*)", text):
            body = m.group(1)
            syms = [x.strip().split(" as ")[0] for x in body.strip("{}").split(",") if x.strip()] if body.startswith("{") else [body]
            testy = is_test_file(f) or any(a <= m.start() < b for a, b in spans)
            for s in syms:
                s = s.split("::")[0]
                refs[(crate_dir.name, s)]["test" if testy else "prod"].add(str(f.relative_to(N)))
                if not testy:
                    users[s][crate_dir.name].add(str(f.relative_to(N)))

# 4. data types: names reachable from public function signatures through fields (only eval types)
def block(text, head):
    i = text.find(head)
    if i < 0:
        return ""
    j = text.find("{", i)
    k = text.find(";", i)
    if j < 0 or (0 <= k < j):
        return text[i:k] if k > 0 else ""
    d = 0
    for t in range(j, len(text)):
        d += text[t] == "{"
        d -= text[t] == "}"
        if d == 0:
            return text[i:t + 1]
    return ""
eval_src = {f: f.read_text() for f in (N / "eval/src").rglob("*.rs") if not is_test_file(f)}
alltext = "\n".join(eval_src.values())
def ident(s):
    return set(re.findall(r"\b[A-Z][A-Za-z0-9_]*\b", s))
sig = {}
for fn in [n for n, (c, g) in pub.items() if c == "fn" and not g]:
    m = re.search(r"pub fn " + fn + r"\b[^{;]*", alltext, re.S)
    sig[fn] = m.group(0) if m else ""
sig_types = collections.defaultdict(set)
for fn, s in sig.items():
    for t in ident(s):
        sig_types[t].add(fn)
reach = set(t for t in sig_types if t in pub)
frontier = list(reach)
while frontier:
    t = frontier.pop()
    b = block(alltext, f"pub struct {t}") or block(alltext, f"pub enum {t}")
    for u in ident(b):
        if u in pub and u not in reach:
            reach.add(u)
            frontier.append(u)

out = {"edges": {k: sorted(v) for k, v in edges.items()}, "eval_root_public": {}, "signatures": {k: " ".join(v.split()) for k, v in sig.items()}}
for n, (cls, gate) in sorted(pub.items()):
    cons = {c: {"prod": sorted(refs[(c, n)]["prod"]), "test": sorted(refs[(c, n)]["test"])} for c in sorted({k[0] for k in refs if k[1] == n})}
    prod_c = sorted(c for c, v in cons.items() if v["prod"])
    out["eval_root_public"][n] = {"class": cls, "gate": gate, "in_signature": sorted(sig_types.get(n, [])),
                                  "reachable_from_signature": n in reach, "prod_consumers": prod_c,
                                  "test_only_consumers": sorted(c for c, v in cons.items() if v["test"] and not v["prod"])}
json.dump(out, sys.stdout, indent=1)
