"""Deterministic counts for the Eval reference case. Read-only.
1. symbols that Eval (non-test code) uses from model, contract and facts
2. `pub` items in Eval's private modules, and how many the crate root re-exports
3. crate edges: Cargo normal dependencies vs flat-contract grants aggregated to crates
usage: python3 eval_deps.py <repo root>"""
import collections, json, pathlib, re, subprocess, sys

R = pathlib.Path(sys.argv[1])
N = R / "native"
src = [f for f in (N / "eval/src").rglob("*.rs") if not (f.name.endswith("_tests.rs") or "/tests/" in str(f) or f.name == "tests.rs")]
text = {f: f.read_text() for f in src}

def strip_cfg_test(t):
    out, i = [], 0
    for m in re.finditer(r"#\[cfg\(test\)\]", t):
        pass
    cut = re.search(r"#\[cfg\(test\)\]\s*(#\[[^\]]*\]\s*)*mod\s+\w+\s*\{", t)
    return t[: cut.start()] if cut else t

used = collections.defaultdict(set)
for f, t in text.items():
    t = strip_cfg_test(t)
    for m in re.finditer(r"use (archkeel_(?:model|contract|facts|store))::((?:\{[^;]*\})|[A-Za-z_][A-Za-z0-9_:]*)\s*;", t, re.S):
        crate, body = m.group(1), m.group(2)
        names = re.findall(r"[A-Za-z_][A-Za-z0-9_]*", re.sub(r"\b(self|super|crate)\b", "", body))
        # keep only the last segment of a path and each item of a brace list
        if body.startswith("{"):
            names = [n for n in re.findall(r"(?<![A-Za-z0-9_:])([A-Za-z_][A-Za-z0-9_]*)(?=\s*(?:,|\}|\s+as\b))", body)]
        else:
            names = [body.split("::")[-1]]
        used[crate] |= {n for n in names if n and n != "self"}

lib = (N / "eval/src/lib.rs").read_text()
reexported = set()
for m in re.finditer(r"pub use [a-z_]+::(\{[^}]*\}|[A-Za-z_]+);", lib):
    reexported |= {x.strip() for x in m.group(1).strip("{}").split(",") if x.strip()}
pubs = []
for f, t in text.items():
    if f.name == "lib.rs":
        continue
    t = strip_cfg_test(t)
    for m in re.finditer(r"^pub (?!\()(?:const |async |unsafe )*(fn|struct|enum|type|trait|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)", t, re.M):
        pubs.append((f.name, m.group(1), m.group(2)))
internal = [p for p in pubs if p[2] not in reexported]

meta = json.loads(subprocess.check_output(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"], cwd=N))
names = {p["name"] for p in meta["packages"]}
cargo = {(p["name"], d["name"]) for p in meta["packages"] for d in p["dependencies"] if d["name"] in names and (d["kind"] is None)}
flat = json.load(open(N / "architecture-contract.json"))
parts = json.load(open(pathlib.Path(__file__).resolve().parent / "crate_parts.json"))
crate_dir = {p: d for d, ps in parts.items() for p in ps}
cname = lambda d: json.loads(json.dumps(re.search(r'name = "([^"]+)"', (N / d / "Cargo.toml").read_text()).group(1)))
lab = {x["label"]: x["id"] for x in flat["components"]}
grants = set()
for x in flat["components"]:
    for r in x.get("requires", []):
        t = lab.get(r["component"])
        if t and crate_dir.get(t) and crate_dir.get(x["id"]) and crate_dir[t] != crate_dir[x["id"]]:
            grants.add((cname(crate_dir[x["id"]]), cname(crate_dir[t])))
out = {
    "eval_uses": {c: len(v) for c, v in sorted(used.items())},
    "eval_uses_total": sum(len(v) for v in used.values()),
    "eval_pub_in_private_modules": len(pubs), "reexported_at_root": len([p for p in pubs if p[2] in reexported]),
    "pub_not_reexported": len(internal),
    "pub_not_reexported_by_kind": dict(collections.Counter(p[1] for p in internal)),
    "cargo_edges": len(cargo), "grant_edges_crate_level": len(grants),
    "cargo_without_grant": sorted(f"{a} -> {b}" for a, b in cargo - grants),
    "grant_without_cargo": sorted(f"{a} -> {b}" for a, b in grants - cargo),
}
json.dump(out, sys.stdout, indent=1)
