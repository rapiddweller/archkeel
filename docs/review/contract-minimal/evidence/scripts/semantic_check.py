"""Reference model of the SEMANTIC checks S1 to S12 (contract.schema.json x-semantic). It is a model for review, not product code:
Core has no such check today. It never runs the structural schema. Input: {path: node dict}.
Output: (severity, code, path, message). ERROR refuses an authorized contract. UNSUPPORTED = a rule that cannot be checked for this
element (never PASS). Missing evidence (UNKNOWN) cannot arise here: this test reads the contract only, no measurement."""
import pathlib, re

BUILTIN = {"bool", "integer", "number", "text", "bytes", "unit"}


def identity_of(dir_path, repo, namespace):
    """Derived identity of a directory from its Cargo.toml: namespace + '.' + package name with '_' (native/rust/src/crates.rs:296)."""
    cargo = pathlib.Path(repo) / dir_path / "Cargo.toml"
    if not cargo.exists():
        return None
    m = re.search(r'^name\s*=\s*"([^"]+)"', cargo.read_text(), re.M)
    return f"{namespace}.{m.group(1).replace('-', '_')}" if m else None


def names(t, out):
    """Every type name used in a type expression (bare strings)."""
    if isinstance(t, str):
        out.append(t)
    elif isinstance(t, dict):
        for v in t.values():
            for x in (v if isinstance(v, list) else [v]):
                names(x, out)


def is_result(t):
    return isinstance(t, dict) and "result" in t


def signatures(n):
    for i in n.get("provides", []):
        for o in i["operations"]:
            yield f"{i['id']}.{o['id']}", o
    return


def derive_public(nodes):
    """The authorized public names of each component: derived from bindings. Nothing is written twice."""
    out = {}
    for n in nodes.values():
        ops = [o["binding"]["name"] for i in n.get("provides", []) for o in i["operations"] if "binding" in o]
        tys = [t["binding"]["name"] for t in n.get("types", []) if "binding" in t]
        out[n["id"]] = {"operations": ops, "types": tys}
    return out


def check(nodes, repo=None, namespace="native"):
    out = []
    err = lambda code, path, msg: out.append(("ERROR", code, path, msg))
    comp = {}
    for path, n in nodes.items():
        if n["id"] in comp:
            err("S1", path, f"component id {n['id']!r} repeats in {comp[n['id']][0]!r}")
        comp.setdefault(n["id"], (path, n))
    iface, types = {}, {}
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
            if t["id"] in BUILTIN:
                err("S12", path, f"type id {t['id']!r} is a builtin name")
            seen.add(t["id"])
            types.setdefault(n["id"], set()).add(t["id"])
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
        uses = []
        for where, o in signatures(n):
            if "parameters" not in o and "returns" not in o:
                out.append(("UNSUPPORTED", "S11", path, f"{where}: no signature declared; the signature rule cannot be checked"))
            for p in o.get("parameters", []):
                uses.append((f"{where}.{p['name']}", p["type"]))
            if "returns" in o:
                uses.append((f"{where}.returns", o["returns"]))
            for k, e in enumerate(o.get("errors", [])):
                uses.append((f"{where}.errors[{k}]", e))
            if o.get("errors") and is_result(o.get("returns")):
                err("S7", path, f"{where}: errors repeats the error that the result return type already describes")
        for t in n.get("types", []):
            for f in t.get("fields", []) if t["kind"] == "record" else []:
                uses.append((f"{t['id']}.{f['name']}", f["type"]))
        for where, te in uses:
            found = []
            names(te, found)
            for name in found:
                if name in BUILTIN:
                    continue
                if "." in name:
                    c, tid = name.split(".")
                    if c not in comp or tid not in types.get(c, set()):
                        err("S6", path, f"{where}: {name!r} names no declared type")
                    elif c != n["id"] and (n["id"], c) not in grants:
                        err("S8", path, f"{where}: names a type of {c!r} without a grant")
                elif name not in types.get(n["id"], set()):
                    err("S6", path, f"{where}: {name!r} names no declared type of {n['id']!r}")
        if ident:
            binds = [o["binding"]["name"] for i in n.get("provides", []) for o in i["operations"] if "binding" in o]
            binds += [t["binding"]["name"] for t in n.get("types", []) if "binding" in t]
            for q in binds:
                if not (q == ident or q.startswith(ident + ".") or q.startswith(ident + ":")):
                    err("S9", path, f"binding {q!r} is outside the identity {ident!r} derived from the directory")
        for pos in n.get("presentation", {}).get("positions", []):
            if pos["id"] not in comp:
                err("S10", path, f"position of unknown component {pos['id']!r}")
    return out
