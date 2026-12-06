"""Reference model of ownership rule A on the REAL tracked files. Read-only. Not product code.
Rule A: a directory with .archkeel.json is a component; a file belongs to the nearest component directory above it; a child limits its parent;
a file outside the measuring area (the scan roots) is UNASSIGNED; identities come from Cargo.toml / pyproject.toml / package.json.
usage: python3 ownership_example.py <repo root>"""
import collections, json, os, pathlib, re, subprocess, sys, tomllib

R = pathlib.Path(sys.argv[1])
files = [f for f in subprocess.check_output(["git", "ls-files"], cwd=R, text=True).split("\n") if f]
crates = sorted(d.name for d in (R / "native").iterdir() if (d / "Cargo.toml").exists())
SCAN_ROOTS = ["native", "src/archkeel", "studio/src"]  # the four real scan configurations (browser roots lie inside native/report/assets)


def owners(component_dirs, scan_roots):
    comps = sorted(component_dirs, key=len, reverse=True)
    out = {}
    for f in files:
        if not any(f == r or f.startswith(r + "/") for r in scan_roots):
            out[f] = None
            continue
        out[f] = next((c for c in comps if c == "." or f.startswith(c + "/")), None)
    return out


base = [".", "src/archkeel", "studio"] + [f"native/{c}" for c in crates] + ["native/report/assets"]
valid = owners(base, SCAN_ROOTS)
count = lambda o: collections.Counter(v if v else "UNASSIGNED" for v in o.values())
c1 = count(valid)
no_child = owners([d for d in base if d != "native/report/assets"], SCAN_ROOTS)
c2 = count(no_child)


def identity(dir_):
    p = R / dir_
    if (p / "Cargo.toml").exists():
        return "rust", "native." + tomllib.loads((p / "Cargo.toml").read_text())["package"]["name"].replace("-", "_")
    if dir_ == "src/archkeel":
        name = tomllib.loads((R / "pyproject.toml").read_text())["project"]["name"]
        return ("python", name) if name == p.name else ("python", None)
    pj = p / "package.json"
    if pj.exists():
        n = json.loads(pj.read_text()).get("name")
        return "typescript", n
    return None, None


ids = {d: identity(d) for d in base if d not in (".", "native/report/assets")}
derived = collections.Counter((k, v is not None) for k, v in ids.values())
res = {
    "components": len(base), "tracked_files": len(files),
    "owned_files": sum(v for k, v in c1.items() if k != "UNASSIGNED"), "unassigned_files": c1["UNASSIGNED"],
    "owner_counts": dict(sorted(c1.items(), key=lambda kv: -kv[1])),
    "child_limit": {"native/report with child native/report/assets": c1["native/report"], "native/report/assets": c1["native/report/assets"],
                    "native/report without the child": c2["native/report"], "files that move to the parent when the child is removed": c2["native/report"] - c1["native/report"]},
    "identity_derivation": {f"{k}: derivable": n for (k, ok), n in derived.items() if ok} | {f"{k}: NOT derivable": n for (k, ok), n in derived.items() if not ok},
    "not_derivable": [d for d, (k, v) in ids.items() if v is None],
    "unassigned_by_top_dir": dict(collections.Counter(f.split("/")[0] for f, o in valid.items() if o is None).most_common(9)),
}
json.dump(res, sys.stdout, indent=1)
