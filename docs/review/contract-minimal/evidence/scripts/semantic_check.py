"""Reference model of the SEMANTIC checks S1 to S10 (see contract.schema.json x-semantic). It is a model for review,
not product code: Core has no such check today. It never runs the structural schema. Input: {path: node dict}.
Output: list of (severity, code, path, message). severity ERROR refuses an authorized contract; UNKNOWN means "not enforceable"."""
import json, pathlib, re


def identity_of(dir_path, repo, namespace_by_dir):
    """Derived identity of a directory from its Cargo.toml: namespace + '.' + package name with '_' (crates.rs:296)."""
    cargo = pathlib.Path(repo) / dir_path / "Cargo.toml"
    if not cargo.exists():
        return None
    m = re.search(r'^name\s*=\s*"([^"]+)"', cargo.read_text(), re.M)
    ns = namespace_by_dir
    return f"{ns}.{m.group(1).replace('-', '_')}" if m else None


def walk(shape, found):
    if isinstance(shape, dict):
        found.append(shape)
        for k in ("head", "inner", "owner"):
            if k in shape:
                walk(shape[k], found)
        for k in ("args", "arms"):
            for a in shape.get(k, []):
                walk(a, found)


def check(nodes, repo=None, namespace="native"):
    out = []
    err = lambda code, path, msg: out.append(("ERROR", code, path, msg))
    comp = {}
    for path, n in nodes.items():
        if n["id"] in comp:
            err("S1", path, f"component id {n['id']!r} repeats in {comp[n['id']][0]!r}")
        comp.setdefault(n["id"], (path, n))
    declared_types = {}  # qualified_name -> [component id]
    iface = {}           # (component, interface id) -> {op ids}
    owner_of_type = {}
    for path, n in nodes.items():
        seen = set()
        for i in n.get("provides", []):
            if i["id"] in seen:
                err("S1", path, f"id {i['id']!r} repeats in component {n['id']!r}")
            seen.add(i["id"])
            ops = set()
            for o in i["operations"]:
                if o["id"] in ops:
                    err("S1", path, f"operation id {o['id']!r} repeats in interface {i['id']!r}")
                ops.add(o["id"])
            iface[(n["id"], i["id"])] = ops
        for t in n.get("types", []):
            if t["id"] in seen:
                err("S1", path, f"id {t['id']!r} repeats in component {n['id']!r}")
            seen.add(t["id"])
            declared_types.setdefault(t["binding"]["qualified_name"], []).append(n["id"])
            owner_of_type[t["binding"]["qualified_name"]] = n["id"]
    grants = {}
    for path, n in nodes.items():
        for g in n.get("requires", []):
            if g["component"] not in comp:
                err("S2", path, f"requires unknown component {g['component']!r}")
                continue
            if g["component"] == n["id"]:
                err("S2", path, f"component {n['id']!r} requires itself")
            grants.setdefault((n["id"], g["component"]), g.get("through"))
            for t in g.get("through", []):
                a, b = t.split(".")
                if b not in iface.get((g["component"], a), set()):
                    err("S3", path, f"through {t!r} names no operation that {g['component']!r} declares")
    for path, n in nodes.items():
        for q in n.get("required_interfaces", []):
            if q["provider"] not in comp:
                err("S2", path, f"required interface from unknown provider {q['provider']!r}")
                continue
            ops = iface.get((q["provider"], q["interface"]))
            if ops is None:
                err("S4", path, f"provider {q['provider']!r} declares no interface {q['interface']!r}")
                continue
            for o in q.get("operations", []):
                if o not in ops:
                    err("S4", path, f"interface {q['interface']!r} has no operation {o!r}")
            key = (n["id"], q["provider"])
            if key not in grants:
                err("S5", path, f"need of {q['provider']}.{q['interface']} has no grant (contradiction)")
            elif grants[key] is not None:
                for o in q.get("operations", sorted(ops)):
                    if f"{q['interface']}.{o}" not in grants[key]:
                        err("S5", path, f"need of {q['interface']}.{o} is not covered by the grant through")
    for path, n in nodes.items():
        dirp = str(pathlib.PurePosixPath(path).parent)
        ident = identity_of("." if dirp == "." else dirp, repo, namespace) if repo else None
        shapes = []
        for i in n.get("provides", []):
            for o in i["operations"]:
                for p in o.get("parameters", []):
                    shapes.append((f"{i['id']}.{o['id']}.{p['name']}", p["shape"]))
                if "returns" in o:
                    shapes.append((f"{i['id']}.{o['id']}.returns", o["returns"]))
        for t in n.get("types", []):
            for f in t.get("fields", []):
                shapes.append((f"{t['id']}.{f['name']}", f["shape"]))
        for where, sh in shapes:
            parts = []
            walk(sh, parts)
            for s in parts:
                if s.get("shape") == "named":
                    b = s["binding"]
                    if b["binding"] == "defined":
                        if "definition_id" in b:
                            err("S7", path, f"{where}: definition_id is an observed fact id")
                        tgt = b["target"]
                        owners = declared_types.get(tgt, [])
                        if len(owners) != 1:
                            err("S6", path, f"{where}: {tgt!r} resolves to {len(owners)} declared types")
                        elif owners[0] != n["id"] and (n["id"], owners[0]) not in grants:
                            err("S8", path, f"{where}: names a type of {owners[0]!r} without a grant")
                    if b["binding"] == "unproven":
                        out.append(("UNKNOWN", "S7", path, f"{where}: shape part {s['text']!r} is {b['cause']}"))
                if s.get("shape") in ("unreadable", "forward", "unannotated"):
                    out.append(("UNKNOWN", "S7", path, f"{where}: shape {s['shape']}"))
        if ident:
            binds = [o["binding"]["qualified_name"] for i in n.get("provides", []) for o in i["operations"] if "binding" in o]
            binds += [t["binding"]["qualified_name"] for t in n.get("types", [])]
            for q in binds:
                if not (q == ident or q.startswith(ident + ".") or q.startswith(ident + ":")):
                    err("S9", path, f"binding {q!r} is outside the identity {ident!r} derived from the directory")
        for pos in n.get("presentation", {}).get("positions", []):
            if pos["id"] not in comp:
                err("S10", path, f"position of unknown component {pos['id']!r}")
    return out
