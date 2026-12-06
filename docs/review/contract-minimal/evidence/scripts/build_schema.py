"""Assemble contract.schema.json. The TypeShape part is NOT written by hand: it is the closure of `TypeShape` taken
mechanically from the schema that schemars generates from the Rust types of `archkeel-facts`
(`native/facts/schema/archkeel-facts-15.schema.json`). The node part is the hand-written review proposal until a Rust grammar exists.
usage: python3 build_schema.py <repo root> <out file>"""
import json, sys, pathlib

R = pathlib.Path(sys.argv[1])
OUT = pathlib.Path(sys.argv[2])
FACTS = "native/facts/schema/archkeel-facts-15.schema.json"
facts = json.load(open(R / FACTS))["$defs"]


def refs(o, acc):
    if isinstance(o, dict):
        r = o.get("$ref")
        if isinstance(r, str) and r.startswith("#/$defs/"):
            acc.add(r.rsplit("/", 1)[1])
        for v in o.values():
            refs(v, acc)
    elif isinstance(o, list):
        for v in o:
            refs(v, acc)


closure, todo = {}, ["TypeShape"]
while todo:
    n = todo.pop()
    if n in closure:
        continue
    closure[n] = facts[n]
    a = set()
    refs(facts[n], a)
    todo += sorted(a)

slug = {"type": "string", "pattern": "^[a-z0-9][a-z0-9_-]*$"}
ident = {"type": "string", "pattern": "^[A-Za-z_][A-Za-z0-9_]*$"}
text = {"type": "string", "pattern": "\\S"}
S = lambda r: {"$ref": "#/$defs/" + r}
node_defs = {
    "slug": slug, "identifier": ident, "text": text,
    "texts": {"type": "array", "uniqueItems": True, "items": S("text")},
    "safePath": {"type": "string", "pattern": "^(?!/)(?!.*\\.\\.)[A-Za-z0-9_./@-]+$"},
    "qualifiedName": {"type": "string", "pattern": "^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_]*)*(:[A-Za-z_][A-Za-z0-9_]*)?$"},
    "language": {"enum": ["rust", "python", "typescript", "dart"]},
    "operationRef": {"description": "interface-id.operation-id, local to the provider that the grant names.", "type": "string",
                     "pattern": "^[a-z0-9][a-z0-9_-]*\\.[a-z0-9][a-z0-9_-]*$"},
    "CodeBinding": {"description": "The only link from a design element to code, written when the code exists. No path.", "x-tag": "E",
                    "type": "object", "additionalProperties": False, "required": ["language", "qualified_name"],
                    "properties": {"language": S("language"), "qualified_name": S("qualifiedName")}},
    "Parameter": {"description": "name and the FACTS type shape. Nothing else of the observed parameter.", "x-tag": "N", "type": "object",
                  "additionalProperties": False, "required": ["name", "shape"],
                  "properties": {"name": S("identifier"), "shape": S("TypeShape")}},
    "Operation": {"x-tag": "N", "type": "object", "additionalProperties": False, "required": ["id", "name"],
                  "description": "The error type is not stored: it is argument 1 of a Result return shape (the FACTS rule, returns_error_index).",
                  "properties": {"id": S("slug"), "name": S("identifier"),
                                 "parameters": {"type": "array", "items": S("Parameter")},
                                 "returns": S("TypeShape"), "binding": S("CodeBinding")}},
    "Interface": {"x-tag": "N", "type": "object", "additionalProperties": False, "required": ["id", "name", "operations"],
                  "description": "Defined once, at the provider. public and publishes are derived from it.",
                  "properties": {"id": S("slug"), "name": S("identifier"),
                                 "operations": {"type": "array", "minItems": 1, "items": S("Operation")}, "binding": S("CodeBinding")}},
    "Field": {"type": "object", "additionalProperties": False, "required": ["name", "shape"],
              "properties": {"name": S("identifier"), "shape": S("TypeShape")}},
    "DataType": {"x-tag": "N", "type": "object", "additionalProperties": False, "required": ["id", "name", "kind", "binding"],
                 "description": "Only a type that a consumer must know. opaque = identity only; enumeration = the closed values; record = fields that a consumer reads.",
                 "properties": {"id": S("slug"), "name": S("identifier"), "kind": {"enum": ["record", "enumeration", "opaque"]},
                                "fields": {"type": "array", "minItems": 1, "items": S("Field")},
                                "values": {"type": "array", "minItems": 1, "uniqueItems": True, "items": S("identifier")},
                                "binding": S("CodeBinding")},
                 "allOf": [
                     {"if": {"properties": {"kind": {"const": "record"}}, "required": ["kind"]}, "then": {"required": ["fields"], "not": {"required": ["values"]}}},
                     {"if": {"properties": {"kind": {"const": "enumeration"}}, "required": ["kind"]}, "then": {"required": ["values"], "not": {"required": ["fields"]}}},
                     {"if": {"properties": {"kind": {"const": "opaque"}}, "required": ["kind"]}, "then": {"not": {"anyOf": [{"required": ["fields"]}, {"required": ["values"]}]}}}]},
    "Grant": {"description": "MAY USE. The only statement that allows a dependency.", "x-tag": "E", "type": "object", "additionalProperties": False,
              "required": ["component", "rationale"],
              "properties": {"component": S("slug"), "rationale": S("text"),
                             "through": {"type": "array", "minItems": 1, "uniqueItems": True, "items": S("operationRef")}}},
    "Need": {"description": "NEEDS BY DESIGN. Grants nothing. No through, no permission field.", "x-tag": "A", "type": "object",
             "additionalProperties": False, "required": ["provider", "interface", "rationale"],
             "properties": {"provider": S("slug"), "interface": S("slug"),
                            "operations": {"type": "array", "minItems": 1, "uniqueItems": True, "items": S("slug")}, "rationale": S("text")}},
    "Presentation": {"description": "Layout only.", "x-tag": "A", "type": "object", "additionalProperties": False, "required": ["positions"],
                     "properties": {"positions": {"type": "array", "items": {"type": "object", "additionalProperties": False,
                                    "required": ["id", "x", "y"], "properties": {"id": S("slug"), "x": {"type": "number"}, "y": {"type": "number"}}}}}},
    "Scan": {"description": "The measuring area. It is not ownership.", "x-tag": "E", "type": "object", "additionalProperties": False,
             "required": ["language", "roots", "namespace"],
             "properties": {"language": S("language"),
                            "roots": {"type": "array", "minItems": 1, "uniqueItems": True, "items": S("safePath")},
                            "namespace": S("text"), "tsconfig": S("safePath")}},
    "Rule": {"description": "Applicable rule, root only. Three kinds modelled. Today Core still requires provenance and decided_by on a rule.", "x-tag": "E",
             "type": "object", "additionalProperties": False, "required": ["id", "kind", "rationale"],
             "properties": {"id": S("slug"), "kind": {"enum": ["complete_requires", "interface_boundary", "no_component_cycles"]},
                            "rationale": S("text"), "provenance": S("texts")}},
    "Common": {"type": "object", "required": ["schema", "id", "responsibilities"], "properties": {
        "schema": {"const": "archkeel-contract-5", "x-tag": "E"}, "id": {**S("slug"), "x-tag": "E"},
        "responsibilities": {**S("texts"), "x-tag": "E"}, "forbidden_responsibilities": {**S("texts"), "x-tag": "E"},
        "layer": {**S("text"), "x-tag": "E"},
        "provides": {"type": "array", "items": S("Interface"), "x-tag": "N"},
        "types": {"type": "array", "items": S("DataType"), "x-tag": "N"},
        "requires": {"type": "array", "items": S("Grant"), "x-tag": "E"},
        "required_interfaces": {"type": "array", "items": S("Need"), "x-tag": "A"},
        "scan": {**S("Scan"), "x-tag": "E"}, "presentation": {**S("Presentation"), "x-tag": "A"}}},
    "ChildNode": {"allOf": [S("Common")], "unevaluatedProperties": False},
    "RootNode": {"allOf": [S("Common"), {"properties": {
        "rules": {"type": "array", "items": S("Rule"), "x-tag": "E"},
        "declarations": {"type": "object", "x-tag": "E", "description": "LEGACY opaque carrier; replaced by provides and types."}}}],
        "unevaluatedProperties": False},
}
semantic = [
    "S1 ids are unique: components in the tree; interfaces and types in one component; operations in one interface.",
    "S2 requires.component and required_interfaces.provider name a declared component; no self-require.",
    "S3 requires.through[i] = interface.operation resolves to an operation that the provider declares.",
    "S4 required_interfaces.interface and .operations resolve in the provider's provides.",
    "S5 a need without a grant that covers its operations is a visible contradiction (draft: warning; admitted contract: refusal).",
    "S6 every Named shape with binding `defined` resolves, by target = binding.qualified_name, to exactly one declared type.",
    "S7 a declared shape holds no definition_id (an observed fact id). A shape with an unproven or unreadable part is UNKNOWN, never PASS.",
    "S8 a signature that names a type of another component needs a grant to that component.",
    "S9 every binding.qualified_name lies in the crate, package or module identity of the owning directory (derived from Cargo.toml, pyproject.toml, package.json).",
    "S10 presentation.positions[].id names a declared component.",
]
schema = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "$id": "urn:archkeel:review:contract-minimal:contract.schema.json",
    "title": "PROPOSED input schema of .archkeel.json (review artifact; Rust stays the authority)",
    "description": "REVIEW ONLY. Entry points #/$defs/RootNode and #/$defs/ChildNode (the path decides which). x-tag: E exists today and Core accepts it, A approved extension (held), N proposal. $defs TypeShape, Binding, FactId, Family, Unproven, Unreadable are generated from the Rust types of archkeel-facts (" + FACTS + "); do not edit them here.",
    "$ref": "#/$defs/ChildNode",
    "x-semantic": semantic,
    "x-generated": {"from": FACTS, "defs": sorted(closure)},
    "$defs": {**node_defs, **closure},
}
OUT.write_text(json.dumps(schema, indent=2) + "\n")
print("generated defs:", sorted(closure))
