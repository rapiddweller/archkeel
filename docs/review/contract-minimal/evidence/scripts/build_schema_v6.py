"""Assemble contract.schema.json from the schema that schemars GENERATES from the Rust grammar types (evidence/grammar-v6/src/main.rs).
Added by hand: entry-point names, the `x-semantic` text, the x-tag marks. Nothing else.
usage: python3 build_schema_v6.py <generated.json from `grammar-v6 schema`> <node-existing.json from `grammar-v6 nodeschema`> <out file>"""
import json, sys, pathlib
gen = json.load(open(sys.argv[1])); existing = json.load(open(sys.argv[2]))   # existing = `grammar-v6 nodeschema`: the schema that archkeel_contract itself generates for today's node
OUT = pathlib.Path(sys.argv[3])
defs, entry = {}, {}
for key, name in (("child", "ChildNode"), ("root", "RootNode"), ("layout", "LayoutFile")):
    top = dict(gen[key]); defs.update(top.pop("$defs", {})); top.pop("$schema", None); entry[name] = top
# rules and declarations: today's typed definitions, taken as generated (one authority); `null` is no longer a value, an absent key is.
for name in ("Rules", "Declarations"):
    defs.pop(name, None)
for key in ("rules", "declarations"):
    prop = existing["properties"][key]
    if "anyOf" in prop:
        prop = next(x for x in prop["anyOf"] if x != {"type": "null"})
    if isinstance(prop.get("type"), list):
        prop = {**prop, "type": [t for t in prop["type"] if t != "null"][0]}
    for top in entry.values():
        if key in top.get("properties", {}):
            top["properties"][key] = prop
defs.update(existing["$defs"])
tag = {"schema": "today", "id": "today", "responsibilities": "today", "forbidden_responsibilities": "today", "layer": "today", "scan": "today", "requires": "today",
       "rules": "today", "declarations": "today", "decided_by": "today", "lifecycle": "today", "constants": "proposal", "modules": "proposal", "provides": "proposal", "types": "proposal", "required_interfaces": "removed"}
for top in entry.values():
    for prop, t in tag.items():
        if prop in top.get("properties", {}):
            top["properties"][prop] = {**top["properties"][prop], "x-tag": t}
semantic = [
 "SM1 names are unique: component ids in the tree; interface ids, type names and constant names in one component; operation names in one interface; parameter names in one signature; field names in one record.",
 "SM2 requires.component and required_interfaces.provider name a declared component; no self-require; one grant for each provider.",
 "SM3 requires.through[i] = interface.operation resolves to an operation that the provider declares.",
 "SM4 (retired) the need list is removed: it restated the provider. ALLOWED access is the grant; a REQUIRED use is the grant's `obligation`; observed use is a fact, derived by the reader, and is neither.",
 "SM5 (retired) see SM4.",
 "SM6 every type name is a builtin or resolves to a declared type: `Name` in this component, `component.Name` in another.",
 "SM7 `errors` is allowed only when `returns` is not a `result`.",
 "SM8 a signature that names a type of another component needs a grant to that component. A grant covers the provider's authorized types; `through` narrows operations only.",
 "SM9 a layout position names a declared component.",
 "SM10 an operation without a signature is a coverage gap. Core's contract-only test gives no verdict word; Eval reports UNKNOWN (missing evidence), never PASS.",
 "SM13 an explicit binding names an item (`module.path:Name`), never a module path; no two declarations of one tree share a binding. (Structural part: ItemBinding.)",
 "SM14 CORE ONLY, needs collected facts, not run by the reference model: without a binding the derived binding must be unique (Rust: one Cargo package in the directory, the name unique in the crate root); a binding equal to the derived one is refused (SPOT); every binding and every module port names a public item or module that the collector sees.",
 "SM15 each `uses` entry of a grant names a type that the provider declares, once, and lists members (methods, fields or variants) that the type declares. Without an entry a consumer may name and pass the type and use no member.",
 "SM16 a grant lists only module ports that the provider declares. A port is open only when the grant lists it in `modules`; there is no default. An observed import of a closed port is a violation measured by Eval (S6).",
 "SM17 a planned component (`lifecycle: planned`) declares only planned items and no module port (component.rs:57-65). One declaration carries one lifecycle state; there is no second list.",
 "SM18 an `obligation: required` grant must reach something: an operation in `through`, a listed port or a provider type.",
 "SM19 (coverage note) a type with `lifecycle: planned` that no declaration references is a proposed declaration that is not applied; the reader reports it as a GAP.",
 "SM12 a component `layer` appears in the `layers` of a `layer_order` rule when the tree has one.",
 "SM11 a declared type name is not a builtin name (bool integer number text bytes unit).",
]
schema = {"$schema": "https://json-schema.org/draft/2020-12/schema", "$id": "urn:archkeel:review:contract-minimal:contract.schema.json",
 "title": "PROPOSED input schema of .archkeel.json, marker archkeel-contract-6, GENERATED from the Rust grammar types (review artifact)",
 "description": "REVIEW ONLY. Entry points #/$defs/RootNode (repository root), #/$defs/ChildNode (every other file) and #/$defs/LayoutFile (.archkeel.layout.json); the path decides. The schema is a necessary-condition filter: patterns are HINTS written beside the reader predicates (copied from native/contract/src/names.rs and policy/reference.rs); parity.py runs the corpus through predicate, pattern and today's Core. Rule kinds and fields come from archkeel_contract::rule_forms().",
 "$ref": "#/$defs/ChildNode", "x-semantic": semantic,
 "x-generated": {"from": "evidence/grammar-v6/src/main.rs", "tool": "schemars =1.2.3", "defs": sorted(defs)}, "$defs": {**defs, **entry}}
OUT.write_text(json.dumps(schema, indent=2) + "\n"); print("defs:", len(defs) + 3)
