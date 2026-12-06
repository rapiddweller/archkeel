"""Per-crate inventory of the Rust core: authorized interfaces, public symbols, observed usage, dependencies. Read-only.
Tools (named so that every count can be reproduced):
  - public symbols: rustdoc JSON, `RUSTC_BOOTSTRAP=1 RUSTDOCFLAGS="-Z unstable-options --output-format json" cargo rustdoc --offline -p <crate> --lib`
    (CARGO_TARGET_DIR = a scratch directory). Items reachable from the crate root through public modules and `pub use`.
  - authorized interfaces: the `public` lists of native/architecture-contract.json
  - observed usage: every `archkeel_<crate>::` path in the production code of the other crates (text analysis, `use` trees flattened,
    `#[cfg(test)]` spans and test files split off)
  - dependencies: `cargo metadata --offline --no-deps --format-version 1`
usage: python3 system_inventory.py <repo root> <rustdoc json dir>"""
import collections, json, pathlib, re, subprocess, sys

R = pathlib.Path(sys.argv[1])
DOC = pathlib.Path(sys.argv[2]) / "doc"
N = R / "native"
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"], cwd=N))
pkgs = {p["name"]: p for p in meta["packages"]}
dir_of = {p["name"]: pathlib.Path(p["manifest_path"]).parent.name for p in meta["packages"]}
ident = lambda n: n.replace("-", "_")
CRATES = sorted(n for n in pkgs if n.startswith("archkeel-"))

# ---------- public symbols from rustdoc JSON ----------
KINDS = {"function", "struct", "enum", "union", "trait", "type_alias", "constant", "static", "macro", "proc_macro"}
EXPOSED = {"struct", "enum", "union", "trait", "type_alias"}


def surface(crate):
    f = DOC / f"{ident(crate)}.json"
    if not f.exists():
        return None
    d = json.load(open(f))
    idx = d["index"]
    syms, mods = {}, set()  # name -> (kind, id)

    def walk(mid, seen):
        item = idx.get(str(mid))
        if not item or mid in seen:
            return
        seen.add(mid)
        inner = item["inner"]
        if "module" in inner:
            for c in inner["module"]["items"]:
                ch = idx.get(str(c))
                if ch is None:
                    continue
                if ch.get("visibility") != "public" and "use" not in ch["inner"]:
                    continue
                if "module" in ch["inner"]:
                    if ch.get("visibility") == "public":
                        mods.add(ch["name"])
                    walk(c, seen)
                elif "use" in ch["inner"]:
                    u = ch["inner"]["use"]
                    if ch.get("visibility") != "public":
                        continue
                    if u["is_glob"]:
                        t = idx.get(str(u["id"])) if u.get("id") is not None else None
                        if t and "module" in t["inner"]:
                            walk(u["id"], seen)
                    else:
                        t = idx.get(str(u["id"])) if u.get("id") is not None else None
                        if t:
                            k = next(iter(t["inner"]))
                            if k in KINDS:
                                syms[u["name"]] = (k, u["id"])
                else:
                    k = next(iter(ch["inner"]))
                    if k in KINDS and ch.get("name"):
                        syms[ch["name"]] = (k, c)

    walk(d["root"], set())
    return d, syms, mods


def type_ids(node, out):
    """Every resolved_path id inside a type or signature (generic walk)."""
    if isinstance(node, dict):
        rp = node.get("resolved_path")
        if isinstance(rp, dict) and rp.get("id") is not None:
            out.add(rp["id"])
        for v in node.values():
            type_ids(v, out)
    elif isinstance(node, list):
        for v in node:
            type_ids(v, out)


def children(idx, item):
    """Items whose types a public item exposes: fields, variants, inherent methods."""
    inner = item["inner"]
    out = []
    k = next(iter(inner))
    if k == "struct":
        kind = inner["struct"]["kind"]
        if isinstance(kind, dict) and "plain" in kind:
            out += kind["plain"]["fields"]
        if isinstance(kind, dict) and "tuple" in kind:
            out += [x for x in kind["tuple"] if x is not None]
        out += inner["struct"].get("impls", [])
    elif k == "enum":
        out += inner["enum"]["variants"] + inner["enum"].get("impls", [])
    elif k == "union":
        out += inner["union"]["fields"] + inner["union"].get("impls", [])
    elif k == "trait":
        out += inner["trait"]["items"]
    elif k == "variant":
        v = inner["variant"]["kind"]
        if isinstance(v, dict) and "struct" in v:
            out += v["struct"]["fields"]
        if isinstance(v, dict) and "tuple" in v:
            out += [x for x in v["tuple"] if x is not None]
    elif k == "impl":
        if inner["impl"].get("trait") is None:
            out += inner["impl"]["items"]
    return out


def needed_closure(d, roots):
    """Public items that the signatures and fields of `roots` expose (the types that a consumer needs through other types)."""
    idx = d["index"]
    seen, todo = set(), list(roots)
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        item = idx.get(str(i))
        if not item:
            continue
        ids = set()
        type_ids(item["inner"], ids)
        todo += [x for x in ids if str(x) in idx]
        todo += [c for c in children(idx, item) if str(c) in idx]
    return seen


PUBMODS = {}
for _c in CRATES:
    _s = surface(_c)
    PUBMODS[_c] = _s[2] if _s else set()


# ---------- observed usage ----------
def test_file(p):
    s = str(p)
    return s.endswith("_tests.rs") or "/tests/" in s or "/examples/" in s or s.endswith("/tests.rs")


def test_spans(text):
    spans = []
    for m in re.finditer(r"#\[cfg\((?:test|any\(test[^\]]*\))\)\]", text):
        rest = re.sub(r"^(\s*#\[[^\]]*\])*", "", text[m.end():])
        item = re.match(r"\s*(pub(\([^)]*\))?\s+)?(async\s+|unsafe\s+)*(fn|use|mod|impl|const|static|struct|enum|type|trait)\b", rest)
        depth, j, opened = 0, m.end(), False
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


def flatten(tree):
    """`{a::B, c::{D, E}, F as G}` -> leaf names B, D, E, F."""
    tree = tree.strip()
    if tree.startswith("{"):
        out, d, cur = [], 0, ""
        for ch in tree[1:-1] + ",":
            if ch in "{":
                d += 1
            if ch in "}":
                d -= 1
            if ch == "," and d == 0:
                if cur.strip():
                    out += flatten(cur.strip())
                cur = ""
            else:
                cur += ch
        return out
    tree = tree.split(" as ")[0].strip()
    if "::" in tree:
        head, rest = tree.split("::", 1)
        return flatten(rest)
    return [tree] if tree and tree != "self" else []


def read_path(text, pos):
    """From `pos` (after `archkeel_x::`) read a path or a brace tree; return (leaves, first-segment-is-module list)."""
    if text[pos] == "{":
        d, j = 0, pos
        while j < len(text):
            d += text[j] == "{"
            d -= text[j] == "}"
            j += 1
            if d == 0:
                break
        return flatten(text[pos:j]), None
    m = re.match(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*", text[pos:])
    if not m:
        return [], None
    segs = m.group(0).split("::")
    end = pos + m.end()
    if text[end:end + 3] == "::{":  # a path followed by a brace tree: `policy::{A, B}`
        leaves, _ = read_path(text, end + 2)
        return leaves, segs
    return [segs[-1]], segs[:-1]


use = collections.defaultdict(lambda: collections.defaultdict(lambda: {"prod": set(), "test": set()}))  # target crate -> symbol -> files
deep = collections.defaultdict(list)  # target crate -> (file:line, path) for paths with a module segment
for p in CRATES:
    src = N / dir_of[p]
    for f in src.rglob("*.rs"):
        if "/target/" in str(f):
            continue
        text = f.read_text()
        spans = test_spans(text)
        for t in CRATES:
            if t == p:
                continue
            for m in re.finditer(rf"\b{ident(t)}::", text):
                leaves, mods = read_path(text, m.end())
                testy = test_file(f) or any(a <= m.start() < b for a, b in spans)
                where = f"{f.relative_to(R)}:{text.count(chr(10), 0, m.start()) + 1}"
                for s in leaves:
                    use[t][s]["test" if testy else "prod"].add((p, where))
                if mods and not testy and mods[0] in PUBMODS[t]:
                    deep[t].append((where, "::".join(mods + leaves)))

# ---------- flat contract ----------
flat = json.load(open(N / "architecture-contract.json"))
parts = json.load(open(pathlib.Path(__file__).resolve().parent / "crate_parts.json"))
crate_of_part = {c: d for d, ps in parts.items() for c in ps}
crate_pkg = {d: n for n, d in dir_of.items()}
auth_entries = collections.defaultdict(list)
for c in flat["components"]:
    d = crate_of_part.get(c["id"])
    if d:
        auth_entries[crate_pkg[d]] += c.get("public", [])
label = {c["label"]: c["id"] for c in flat["components"]}
grants = collections.defaultdict(list)  # (source crate, target crate) -> [(source part, target part)]
for c in flat["components"]:
    for r in c.get("requires", []):
        t = label.get(r["component"])
        if t and crate_of_part.get(t) != crate_of_part.get(c["id"]):
            grants[(crate_pkg[crate_of_part[c["id"]]], crate_pkg[crate_of_part[t]])].append((c["id"], t, r.get("through")))

cargo_edges = {(p["name"], x["name"], x["kind"] or "normal") for p in pkgs.values() for x in p["dependencies"] if x["name"] in pkgs}
out = {"crates": {}, "edges": {}}
DEFS = {}
for c in CRATES:
    s = surface(c)
    row = {"authorized_entries": len(auth_entries[c]), "authorized_distinct_names": len({e.split(":")[-1] for e in auth_entries[c]})}
    if s is None:
        row["note"] = "no library target"
        out["crates"][c] = row
        continue
    d, syms, mods = s
    DEFS[c] = {n: "native/" + (d["index"][str(i)].get("span") or {}).get("filename", "") for n, (k, i) in syms.items()}
    kinds = collections.Counter(k for k, _ in syms.values())
    callable_ = {n for n, (k, _) in syms.items() if k == "function"}
    typeish = {n for n, (k, _) in syms.items() if k in EXPOSED}
    row.update({"public_symbols": len(syms), "public_modules": len(mods), "by_kind": dict(kinds)})
    used_prod = {n for n in syms if use[c][n]["prod"]}
    used_test = {n for n in syms if use[c][n]["test"] and not use[c][n]["prod"]}
    roots = [syms[n][1] for n in used_prod]
    closure = needed_closure(d, roots)
    needed_types = {n for n in typeish if syms[n][1] in closure}
    never = [n for n in syms if n not in used_prod and n not in used_test]
    needed_never = [n for n in never if n in needed_types]
    redundant = [n for n in never if n not in needed_types]
    def at(n):
        sp = d["index"][str(syms[n][1])].get("span") or {}
        return f"native/{sp.get('filename')}:{sp.get('begin', [0])[0]}"
    row.update({"redundant_at": {n: at(n) for n in sorted(redundant)}, "test_only_at": {n: at(n) for n in sorted(used_test)}})
    row.update({"A_used_in_production_by_other_crates": len(used_prod), "B_used_only_in_tests": len(used_test),
                "C_unused_but_needed_through_other_types": len(needed_never), "D_redundant_exports": len(redundant),
                "redundant_names": sorted(redundant), "redundant_functions": sorted(n for n in redundant if syms[n][0] == "function"),
                "test_only": sorted(used_test), "needed_never_used": sorted(needed_never)})
    assert len(used_prod) + len(used_test) + len(never) == len(syms)
    row["methods_public_inherent"] = None
    out["crates"][c] = row
root_part = {}
for c in flat["components"]:
    for e in c.get("exact_modules", []) + c.get("packages", []):
        for n in CRATES:
            if e == f"native.{ident(n)}":
                root_part[n] = c["id"]
for p, t, kind in sorted(cargo_edges):
    refs = {sym for sym, v in use[t].items() if any(pc == p for pc, _ in v["prod"])}
    reft = {sym for sym, v in use[t].items() if any(pc == p for pc, _ in v["test"])}
    g = grants.get((p, t), [])
    inner = [x for x in g if x[1] != root_part.get(t)]
    deeps = [(w, path) for w, path in deep[t] if any(pc == p and w == ww for pc, ww in sum((list(v["prod"]) for v in use[t].values()), []))]
    out["edges"][f"{p} -> {t}"] = {"cargo": kind, "prod_symbols": len(refs), "test_symbols": len(reft), "grants": len(g),
                                   "grants_into_non_root_parts": len(inner), "non_root_grant_targets": sorted({x[1] for x in inner}),
                                   "paths_with_a_module_segment": len(deeps), "example_deep_path": deeps[0] if deeps else None}
for (p, t), g in grants.items():
    if (p, t, "normal") not in cargo_edges and (p, t, "build") not in cargo_edges:
        out["edges"][f"{p} -> {t}"] = {"cargo": "none", "grants": len(g)}
out["root_part"] = root_part

# ---------- part-level grants: observed use of the target part, by the files of the source part ----------
modfile = json.load(open(pathlib.Path(__file__).resolve().parent / "flatmap2.json"))["modfile"]


def claims(comp, mod):
    return mod in comp.get("exact_modules", []) or any(mod == q or mod.startswith(q + ".") for q in comp.get("packages", []))


part_of_file, files_of_part = {}, collections.defaultdict(set)
for mod, f in modfile.items():
    for comp in flat["components"]:
        if claims(comp, mod):
            part_of_file[f] = comp["id"]
            files_of_part[comp["id"]].add(f)
detail = []
for (pc, tc), g in grants.items():
    for (sp, tp, through) in g:
        obs = collections.Counter()
        for sym, v in use[tc].items():
            for (ucrate, where) in v["prod"]:
                if ucrate == pc and where.rsplit(":", 1)[0] in files_of_part[sp]:
                    definer = part_of_file.get(DEFS.get(tc, {}).get(sym, ""), None)
                    obs[(sym, definer)] += 1
        into_target = sorted({sym for (sym, dpart) in obs if dpart == tp})
        elsewhere = sorted({f"{sym}->{dpart}" for (sym, dpart) in obs if dpart != tp})
        detail.append({"source": sp, "target": tp, "through": through, "observed_symbols_defined_in_target": into_target,
                       "observed_other_parts": elsewhere[:6], "source_files": len(files_of_part[sp])})
out["grants_detail"] = detail
out["grants_summary"] = {
    "cross_crate_grants": len(detail),
    "without_observed_use_of_the_target_part": len([x for x in detail if not x["observed_symbols_defined_in_target"]]),
    "of_those_with_any_use_of_the_target_crate": len([x for x in detail if not x["observed_symbols_defined_in_target"] and x["observed_other_parts"]]),
    "into_non_root_parts": len([x for x in detail if x["target"] != root_part.get(crate_pkg[crate_of_part[x["target"]]])]),
}
# ---------- redundant boundaries: identical consumer sets ----------
rev = collections.defaultdict(set)
for p_, t_, k_ in cargo_edges:
    if k_ == "normal":
        rev[t_].add(p_)
same = collections.defaultdict(list)
for c_, ds in rev.items():
    same[frozenset(ds)].append(c_)
out["crate_pairs_with_identical_dependents"] = sorted(sorted(v) for k, v in same.items() if len(v) > 1)
consumers = collections.defaultdict(set)
for c_ in flat["components"]:
    for r_ in c_.get("requires", []):
        t_ = label.get(r_["component"])
        if t_ and crate_of_part.get(t_) == crate_of_part.get(c_["id"]):
            consumers[t_].add(c_["id"])
byset = collections.defaultdict(list)
for t_, cs in consumers.items():
    byset[(crate_of_part[t_], frozenset(cs))].append(t_)
out["internal_part_groups_with_identical_in_crate_consumers"] = [{"crate": k[0], "parts": sorted(v), "consumers": sorted(k[1])} for k, v in byset.items() if len(v) > 1]
root_parts = set(root_part.values())
out["internal_parts"] = len([c_ for c_ in flat["components"] if c_["id"] not in root_parts])
out["crate_root_parts"] = len(root_parts)
out["flat_public_entries_root_form"] = len([e for c_ in flat["components"] for e in c_.get("public", []) if re.fullmatch(r"native\.[a-z_]+:[A-Za-z_0-9]+", e)])
out["flat_public_entries_total"] = sum(len(c_.get("public", [])) for c_ in flat["components"])
out["flat_requires_total"] = sum(len(c_.get("requires", [])) for c_ in flat["components"])
json.dump(out, sys.stdout, indent=1, default=sorted)
