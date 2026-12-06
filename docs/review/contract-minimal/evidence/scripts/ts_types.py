"""Read TypeScript `export interface` declarations of studio/src/studio-model.ts and write them in the v6 type form (records, enumerations).
Handled: string number boolean, `T[]`, `X | null`, `?:` (omittable), `Record<K, V>`, inline object types (named records), string-literal unions (enumerations), unions of tagged objects
(`kind: "..."`, enumerations with carrying values). Anything else becomes an `opaque` type and is listed in LOST with its source text: the contract has no form for it.
`TypeShape` is not copied: it is referenced as `facts.TypeShape` (declared once, in FACTS)."""
import re

LOST = []        # (context, source text, why)
REGISTRY = {}    # name -> type declaration (insertion ordered)
REFS = {"TypeShape": "facts.TypeShape"}


def strip_comments(t): return re.sub(r"//[^\n]*", "", t)
def pascal(s): return "".join(w[:1].upper() + w[1:] for w in re.split(r"[^A-Za-z0-9]+", s) if w)


def body_of(text, header):
    i = text.index(header); j = text.index("{", i); d = 0
    for k in range(j, len(text)):
        if text[k] == "{": d += 1
        elif text[k] == "}":
            d -= 1
            if d == 0: return text[j + 1:k]
    raise ValueError(header)


def split_top(s, sep):
    out, d, cur = [], 0, ""
    for ch in s:
        if ch in "{[(<": d += 1
        elif ch in "}])>": d -= 1
        if ch == sep and d == 0: out.append(cur); cur = ""
        else: cur += ch
    out.append(cur)
    return [x.strip() for x in out if x.strip()]


def fields_of(body):
    res = []
    for f in split_top(strip_comments(body), ";"):
        m = re.match(r"(\w+)(\?)?\s*:\s*(.+)$", f, re.S)
        res.append((m.group(1), bool(m.group(2)), re.sub(r"\s+", " ", m.group(3))))
    return res


def lit(x): return re.fullmatch(r'"([^"]+)"', x.strip())


def conv(t, ctx):
    parts = split_top(t, "|")
    nullable = "null" in parts
    core = [p for p in parts if p not in ("null", "undefined")]
    expr = single(core[0], ctx) if len(core) == 1 else union(core, ctx, t)
    return {"optional": expr} if nullable else expr


def single(x, ctx):
    x = x.strip()
    if x == "string": return "text"
    if x == "number": return "number"
    if x == "boolean": return "bool"
    if x.endswith("[]"): return {"list": single(x[:-2], ctx)}
    if x.startswith("Record<"):
        k, v = split_top(x[len("Record<"):-1], ",")
        return {"map": [single(k, ctx) if k != "string" else "text", conv(v, ctx)]}
    if x.startswith("{"): return register_record(pascal(ctx), x[1:-1])
    if re.fullmatch(r"\w+", x): return REFS.get(x, x)
    return opaque(ctx, x, "no form for this TypeScript type")


def opaque(ctx, src, why):
    name = pascal(ctx); LOST.append((ctx, src, why)); REGISTRY[name] = {"kind": "opaque", "name": name}; return name


def register_record(name, body):
    fs = []
    for n, om, ty in fields_of(body):
        d = {"name": n, "type": conv(ty, f"{name} {n}")}
        if om: d["omittable"] = True
        fs.append(d)
    REGISTRY[name] = {"kind": "record", "name": name, "fields": fs}
    return name


def union(core, ctx, src):
    name = pascal(ctx)
    if all(lit(p) for p in core):
        REGISTRY[name] = {"kind": "enumeration", "name": name, "values": [lit(p).group(1) for p in core]}; return name
    values = []
    for p in core:
        if lit(p): values.append(lit(p).group(1)); continue
        if p.startswith("{"):
            fs = fields_of(p[1:-1]); tag = next((f for f in fs if f[0] == "kind"), None)
            if tag is None: return opaque(ctx, src, "a union of untagged objects")
            names = [lit(x).group(1) for x in split_top(tag[2], "|")]
            rest = [f for f in fs if f[0] != "kind"]
            for nm in names:
                if not rest: values.append(nm)
                else:
                    flds = []
                    for n, om, ty in rest:
                        d = {"name": n, "type": conv(ty, f"{name} {nm} {n}")}
                        if om: d["omittable"] = True
                        flds.append(d)
                    values.append({"name": nm, "fields": flds})
            continue
        return opaque(ctx, src, "a union of different kinds of type (here: boolean, list and null)")
    LOST.append((ctx, src, "internally tagged sum: the tag key `kind` is not part of the contract (wire encoding of an enumeration)"))
    REGISTRY[name] = {"kind": "enumeration", "name": name, "values": values}; return name


def interface(text, name, extra=None, rename=None):
    flds = []
    for n, om, ty in fields_of(body_of(text, f"export interface {name}")):
        d = {"name": n, "type": conv(ty, f"{rename or name} {n}")}
        if om: d["omittable"] = True
        flds.append(d)
    for e in extra or []: flds.append(e)
    REGISTRY[rename or name] = {"kind": "record", "name": rename or name, "fields": flds}
