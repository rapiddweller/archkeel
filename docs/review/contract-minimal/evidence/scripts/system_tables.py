"""Markdown tables for SYSTEM-REVIEW.md from system-inventory.json. usage: python3 system_tables.py system-inventory.json"""
import collections, json, sys
d = json.load(open(sys.argv[1]))
C, E = d["crates"], d["edges"]
rp = set(d["root_part"].values())
short = lambda n: n.replace("archkeel-", "")
out_edges, in_edges = collections.Counter(), collections.Counter()
for k, v in E.items():
    a, b = k.split(" -> ")
    if v["cargo"] == "normal":
        out_edges[a] += 1
        in_edges[b] += 1
g_by = collections.defaultdict(lambda: collections.Counter())
for g in d["grants_detail"]:
    src = next((c for c, p in d["root_part"].items() if False), None)
print("### per crate (level 2)\n")
print("| Crate | A authorized `public` entries | B public symbols (rustdoc) | C used by other crates in production | D used only in tests | E unused but needed through other types | F redundant export candidates | Cargo edges out / in |")
print("|---|---|---|---|---|---|---|---|")
tot = collections.Counter()
for c, v in C.items():
    if "public_symbols" in v:
        row = [v["authorized_entries"], v["public_symbols"], v["A_used_in_production_by_other_crates"], v["B_used_only_in_tests"], v["C_unused_but_needed_through_other_types"], v["D_redundant_exports"]]
    else:
        row = [v["authorized_entries"], "0 (binary)", 0, 0, 0, 0]
    for i, x in enumerate(row):
        tot[i] += x if isinstance(x, int) else 0
    print(f"| `{short(c)}` | " + " | ".join(map(str, row)) + f" | {out_edges[c]} / {in_edges[c]} |")
print("| **total** | " + " | ".join(f"**{tot[i]}**" for i in range(6)) + f" | **{sum(out_edges.values())}** |")
print()
print("### redundant export candidates and test-only exports (with file:line)\n")
print("| Crate | Candidate | Defined at | Kind |")
print("|---|---|---|---|")
for c, v in C.items():
    for n, at in v.get("redundant_at", {}).items():
        if n in v.get("redundant_names", []):
            print(f"| `{short(c)}` | `{n}` | `{at}` | redundant candidate |")
    for n, at in v.get("test_only_at", {}).items():
        print(f"| `{short(c)}` | `{n}` | `{at}` | used only in tests |")
print()
print("### grants without observed use by the source part (level 3 to 4 aggregate)\n")
gs = d["grants_summary"]
print(f"cross-crate grants {gs['cross_crate_grants']}; into non-root parts {gs['into_non_root_parts']}; no observed use of the target part {gs['without_observed_use_of_the_target_part']} (of which {gs['of_those_with_any_use_of_the_target_crate']} use another part of the target crate)\n")
none = [x for x in d["grants_detail"] if not x["observed_symbols_defined_in_target"] and not x["observed_other_parts"]]
print("| Source part | Target part | Source is |")
print("|---|---|---|")
for x in none:
    if x["source"] not in rp:
        print(f"| `{x['source']}` | `{x['target']}` | internal part ({x['source_files']} files) |")
print(f"\n(+ {len([x for x in none if x['source'] in rp])} grants whose source is a crate-root part, one file `lib.rs` or `main.rs`.)")
