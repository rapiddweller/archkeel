"""Reference model of the SEMANTIC checks SM1 to SM11 (contract.schema.json x-semantic). A model for review, not product code.
It never runs the structural schema. Input: {path: node dict}, optional layout files {path: dict}.
Output: (severity, code, path, message). ERROR refuses an authorized contract. COVERAGE = a declared gap; Eval turns it into UNKNOWN.
This test reads the contract only: it emits no verdict word (AGENTS.md: only eval produces verdicts)."""
BUILTIN = {"bool", "integer", "number", "text", "bytes", "unit"}


def names(t, out):
    if isinstance(t, str):
        out.append(t)
    elif isinstance(t, dict):
        for v in t.values():
            for x in (v if isinstance(v, list) else [v]):
                names(x, out)


def dup(items):
    seen, d = set(), []
    for i in items:
        if i in seen and i not in d:
            d.append(i)
        seen.add(i)
    return d


def check(nodes, layouts=None):
    out = []
    err = lambda code, path, msg: out.append(("ERROR", code, path, msg))
    comp = {}
    for path, n in nodes.items():
        if n["id"] in comp:
            err("SM1", path, f"component id {n['id']!r} repeats in {comp[n['id']][0]!r}")
        comp.setdefault(n["id"], (path, n))
    iface, types = {}, {}
    for path, n in nodes.items():
        ids = [i["id"] for i in n.get("provides", [])]
        for d in dup(ids):
            err("SM1", path, f"interface id {d!r} repeats in component {n['id']!r}")
        for i in n.get("provides", []):
            ops = [o["name"] for o in i["operations"]]
            for d in dup(ops):
                err("SM1", path, f"operation {d!r} repeats in interface {i['id']!r}")
            iface[(n["id"], i["id"])] = set(ops)
            for o in i["operations"]:
                for d in dup([p["name"] for p in o.get("signature", {}).get("parameters", [])]):
                    err("SM1", path, f"parameter {d!r} repeats in {i['id']}.{o['name']}")
        tn = [t["name"] for t in n.get("types", [])]
        for d in dup(tn):
            err("SM1", path, f"type name {d!r} repeats in component {n['id']!r}")
        for t in n.get("types", []):
            if t["name"] in BUILTIN:
                err("SM11", path, f"type name {t['name']!r} is a builtin name")
            if t["kind"] == "record":
                for d in dup([f["name"] for f in t["fields"]]):
                    err("SM1", path, f"field {d!r} repeats in record {t['name']!r}")
            if t["kind"] == "enumeration":
                vn = [v if isinstance(v, str) else v["name"] for v in t["values"]]
                for d in dup(vn):
                    err("SM1", path, f"value {d!r} repeats in enumeration {t['name']!r}")
                for v in t["values"]:
                    if isinstance(v, dict):
                        for d in dup([f["name"] for f in v["fields"]]):
                            err("SM1", path, f"field {d!r} repeats in value {v['name']!r} of {t['name']!r}")
        for t in n.get("types", []):
            for d in dup([x["name"] for x in t.get("methods", [])]):
                err("SM1", path, f"method {d!r} repeats in type {t['name']!r}")
            for x in t.get("methods", []):
                for d in dup([q["name"] for q in x.get("signature", {}).get("parameters", [])]):
                    err("SM1", path, f"parameter {d!r} repeats in method {t['name']}.{x['name']}")
        for d in dup([c["name"] for c in n.get("constants", [])]):
            err("SM1", path, f"constant {d!r} repeats in component {n['id']!r}")
        types[n["id"]] = set(tn)
    bound = {}
    for path, n in nodes.items():
        decl = [(o.get("binding"), f"operation {i['id']}.{o['name']}") for i in n.get("provides", []) for o in i["operations"]]
        decl += [(t.get("binding"), f"type {t['name']}") for t in n.get("types", [])] + [(c.get("binding"), f"constant {c['name']}") for c in n.get("constants", [])]
        for b, what in decl:
            if b is None:
                continue
            if b in bound:
                err("SM13", path, f"binding {b!r} of {what} is also the binding of {bound[b]}")
            bound.setdefault(b, what)
    grants = {}
    grant_modules = {}
    for path, n in nodes.items():
        for g in n.get("requires", []):
            if g["component"] not in comp:
                err("SM2", path, f"requires unknown component {g['component']!r}")
                continue
            if g["component"] == n["id"]:
                err("SM2", path, f"component {n['id']!r} requires itself")
            if (n["id"], g["component"]) in grants:
                err("SM2", path, f"two grants for provider {g['component']!r}")
            grants.setdefault((n["id"], g["component"]), g.get("through"))
            grant_modules.setdefault((n["id"], g["component"]), set(g.get("modules", [])))
            for t in g.get("through", []):
                a, b = t.split(".")
                if b not in iface.get((g["component"], a), set()):
                    err("SM3", path, f"through {t!r} names no operation that {g['component']!r} declares")
    mods = {n["id"]: set(n.get("modules", [])) for n in nodes.values()}
    members = {}
    for n in nodes.values():
        for t in n.get("types", []):
            m = {x["name"] for x in t.get("methods", [])}
            if t["kind"] == "record":
                m |= {f["name"] for f in t["fields"]}
            if t["kind"] == "enumeration":
                m |= {v if isinstance(v, str) else v["name"] for v in t["values"]}
            members[(n["id"], t["name"])] = m
    for path, n in nodes.items():
        for g in n.get("requires", []):
            if g["component"] not in comp:
                continue
            for m in g.get("modules", []):
                if m not in mods[g["component"]]:
                    err("SM16", path, f"grant lists module port {m!r} that {g['component']!r} does not declare")
            seen = set()
            for u in g.get("uses", []):
                if u["type"] in seen:
                    err("SM15", path, f"two uses entries for type {u['type']!r} of {g['component']!r}")
                seen.add(u["type"])
                have = members.get((g["component"], u["type"]))
                if have is None:
                    err("SM15", path, f"uses names type {u['type']!r}, which {g['component']!r} does not declare")
                    continue
                for m in u["members"]:
                    if m not in have:
                        err("SM15", path, f"uses member {m!r} is not a method, field or variant of {g['component']}.{u['type']}")
    for path, n in nodes.items():
        for q in n.get("required_interfaces", []):
            if q["provider"] not in comp:
                err("SM2", path, f"required interface from unknown provider {q['provider']!r}")
                continue
            if "interface" not in q and "modules" not in q:
                err("SM4", path, f"need of {q['provider']!r} names neither an interface nor a module port")
            key = (n["id"], q["provider"])
            if "interface" in q:
                ops = iface.get((q["provider"], q["interface"]))
                if ops is None:
                    err("SM4", path, f"provider {q['provider']!r} declares no interface {q['interface']!r}")
                    continue
                for o in q.get("operations", []):
                    if o not in ops:
                        err("SM4", path, f"interface {q['interface']!r} has no operation {o!r}")
                if key not in grants:
                    err("SM5", path, f"need of {q['provider']}.{q['interface']} has no grant (contradiction)")
                elif grants[key] is not None:
                    for o in q.get("operations", sorted(ops)):
                        if f"{q['interface']}.{o}" not in grants[key]:
                            err("SM5", path, f"need of {q['interface']}.{o} is not covered by the grant through")
            for m in q.get("modules", []):
                if m not in mods[q["provider"]]:
                    err("SM4", path, f"provider {q['provider']!r} declares no module port {m!r}")
                elif key not in grants:
                    err("SM5", path, f"need of module port {m!r} has no grant (contradiction)")
                elif grants[key] is not None and m not in grant_modules.get(key, set()):
                    err("SM16", path, f"the grant to {q['provider']!r} is restricted by through; module port {m!r} stays closed unless the grant lists it in modules")
    for path, n in nodes.items():
        uses = []
        for i in n.get("provides", []):
            for o in i["operations"]:
                where = f"{i['id']}.{o['name']}"
                sig = o.get("signature")
                if sig is None and o.get("lifecycle") == "planned":
                    pass
                elif sig is None:
                    out.append(("COVERAGE", "SM10", path, f"{where}: no signature declared"))
                else:
                    uses += [(f"{where}.{p['name']}", p["type"]) for p in sig["parameters"]] + [(f"{where}.returns", sig["returns"])]
                    if o.get("errors") and isinstance(sig["returns"], dict) and "result" in sig["returns"]:
                        err("SM7", path, f"{where}: errors repeats the error that the result return type already describes")
                uses += [(f"{where}.errors[{k}]", e) for k, e in enumerate(o.get("errors", []))]
        for t in n.get("types", []):
            if t["kind"] == "record":
                uses += [(f"{t['name']}.{f['name']}", f["type"]) for f in t["fields"]]
        uses += [(f"constant {c['name']}", c["type"]) for c in n.get("constants", [])]
        for t in n.get("types", []):
            for x in t.get("methods", []):
                sig = x.get("signature")
                if sig is None:
                    if x.get("lifecycle") != "planned":
                        out.append(("COVERAGE", "SM10", path, f"method {t['name']}.{x['name']}: no signature declared"))
                else:
                    uses += [(f"{t['name']}.{x['name']}.{q['name']}", q["type"]) for q in sig["parameters"]] + [(f"{t['name']}.{x['name']}.returns", sig["returns"])]
        for t in n.get("types", []):
            if t["kind"] == "enumeration":
                for v in t["values"]:
                    if isinstance(v, dict):
                        uses += [(f"{t['name']}.{v['name']}.{f['name']}", f["type"]) for f in v["fields"]]
        for where, te in uses:
            found = []
            names(te, found)
            for name in found:
                if name in BUILTIN:
                    continue
                if "." in name:
                    c, tid = name.split(".")
                    if c not in comp or tid not in types.get(c, set()):
                        err("SM6", path, f"{where}: {name!r} names no declared type")
                    elif c != n["id"] and (n["id"], c) not in grants:
                        err("SM8", path, f"{where}: names a type of {c!r} without a grant")
                elif name not in types.get(n["id"], set()):
                    err("SM6", path, f"{where}: {name!r} names no declared type of {n['id']!r}")
    layers = [r.get("layers", []) for n in nodes.values() for r in n.get("rules", []) if r.get("kind") == "layer_order"]
    for path, n in nodes.items():
        if "layer" in n and layers and not any(n["layer"] in l for l in layers):
            err("SM12", path, f"layer {n['layer']!r} is not in the layers of the layer_order rule")
    for path, n in nodes.items():
        if n.get("lifecycle") == "planned":
            items = [(f"operation {i['id']}.{o['name']}", o) for i in n.get("provides", []) for o in i["operations"]] + [(f"type {t['name']}", t) for t in n.get("types", [])] + [(f"constant {c['name']}", c) for c in n.get("constants", [])]
            for what, it in items:
                if it.get("lifecycle") != "planned":
                    err("SM17", path, f"component {n['id']!r} is planned and cannot claim a built {what}")
            if n.get("modules"):
                err("SM17", path, f"component {n['id']!r} is planned and cannot claim a module port")
    for path, lay in (layouts or {}).items():
        for pos in lay["positions"]:
            if pos["id"] not in comp:
                err("SM9", path, f"position of unknown component {pos['id']!r}")
    return out
