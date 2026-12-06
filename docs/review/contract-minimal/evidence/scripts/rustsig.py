"""Rust (rustdoc JSON) types -> the declared type form, with QUALIFIED identities: a type of another crate is `component.Name`, a type of the crate itself is `Name`.
Generic parameters and `impl Trait` give the wildcard "*" and a note: they are never an exact match (a coverage gap)."""
INT = {"u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize"}
CRATE = {"archkeel_model": "model", "archkeel_contract": "contract", "archkeel_facts": "facts", "archkeel_eval": "eval", "archkeel_report": "report"}
class Doc:
    def __init__(self, rd): self.rd = rd; self.idx = rd["index"]; self.paths = rd["paths"]; self.ext = rd["external_crates"]
    def qual(self, id_, name):
        p = self.paths.get(str(id_))
        if not p or p["crate_id"] == 0: return name
        c = self.ext[str(p["crate_id"])]["name"]; return f"{CRATE.get(c, c.removeprefix('archkeel_'))}.{name}"
    def conv(self, t, notes):
        if "primitive" in t:
            p = t["primitive"]; return "bool" if p == "bool" else "integer" if p in INT else "number" if p in ("f32", "f64") else "text" if p in ("str", "char") else p
        if "borrowed_ref" in t: return self.conv(t["borrowed_ref"]["type"], notes)
        if "tuple" in t: return "unit" if not t["tuple"] else {"tuple": [self.conv(x, notes) for x in t["tuple"]]}
        if "slice" in t: return {"list": self.conv(t["slice"], notes)}
        if "array" in t: e = self.conv(t["array"]["type"], notes); return {"tuple": [e] * int(t["array"]["len"])}
        if "generic" in t: notes.append(f"generic {t['generic']}"); return "*"
        if "impl_trait" in t:
            for b in t["impl_trait"]:
                tp = b.get("trait_bound", {}).get("trait", {})
                if tp.get("path", "").endswith("IntoIterator"):
                    c = next(iter(tp.get("args", {}).get("angle_bracketed", {}).get("constraints") or []), None)
                    notes.append("impl IntoIterator"); return {"list": self.conv(c["binding"]["equality"]["type"], notes)}
            notes.append("impl Trait"); return "*"
        if "resolved_path" in t:
            rp = t["resolved_path"]; name = rp["path"].split("::")[-1]
            a = [x["type"] for x in (rp.get("args") or {}).get("angle_bracketed", {}).get("args", []) if "type" in x]
            if name == "Option": return {"optional": self.conv(a[0], notes)}
            if name in ("Vec", "VecDeque", "BTreeSet", "HashSet"): return {"list": self.conv(a[0], notes)}
            if name in ("BTreeMap", "HashMap"): return {"map": [self.conv(a[0], notes), self.conv(a[1], notes)]}
            if name == "Result": return {"result": [self.conv(a[0], notes), self.conv(a[1], notes)]}
            if name in ("Box", "Arc", "Rc", "Cow"): return self.conv(a[0], notes)
            if name in ("String", "Path", "PathBuf", "str"): return "text"
            return self.qual(rp["id"], name)
        if "qualified_path" in t: return t["qualified_path"]["name"]
        return "?"
def same(decl, real):
    """Exact comparison with qualified identities. A wildcard is NOT exact: the caller reports a gap."""
    if real == "*": return False
    if isinstance(decl, str) or isinstance(real, str): return decl == real
    if decl.keys() != real.keys(): return False
    k = next(iter(decl)); dv, rv = decl[k], real[k]
    if isinstance(dv, list): return len(dv) == len(rv) and all(same(a, b) for a, b in zip(dv, rv))
    return same(dv, rv)
def has_wild(real):
    if real == "*": return True
    if isinstance(real, str): return False
    return any(has_wild(x) for v in real.values() for x in (v if isinstance(v, list) else [v]))
