# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the map reply against its one authority: `schema/studio-map-page.schema.json`."""

import copy
import json
import sqlite3
from pathlib import Path

import jsonschema
import pytest
from test_explorer_identity import _store

from archkeel.explorer.map.nodes import MapNode, StructuralKind
from archkeel.explorer.map.relations import ScopedEdge
from archkeel.explorer.query.dispatch import query

SCHEMA = json.loads(
    (Path(__file__).parents[1] / "schema" / "studio-map-page.schema.json").read_text("utf-8")
)
VALIDATOR = jsonschema.Draft7Validator(SCHEMA)

# Keys that older replies carried and that no consumer reads from the map (see the PR text).
REMOVED = {
    "contract_digest", "edge_id", "facts", "facts_truncated", "imports", "rules",
    "component", "evidence_id", "exact_modules", "ownership", "packages", "part_candidates",
    "planned_public", "provenance",
}  # fmt: skip

STRUCTURAL_KINDS = frozenset(kind.value for kind in StructuralKind)


def _replies(tmp_path: Path, native_schema: str) -> dict[str, dict]:
    path = tmp_path / "schema.sqlite"
    shape = {"shape": "primitive", "text": "int", "name": "int"}
    signature = {
        "visibility_detail": {"kind": "public", "basis": "declared", "spelling": "pub"},
        "signature_complete": True,
        "returns": "int",
        "returns_shape": shape,
        "parameters": [{"name": "a", "annotation": "int", "shape": shape}],
    }
    inside = 'module@["first","inside"]'
    outside = 'module@["first","outside"]'
    f = 'definition@["first","f"]'
    g = 'definition@["first","g"]'
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind="verification", root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,?)",
            [
                ("part:first", "First", "part", "system", "{}"),
                ("part:second", "Second", "part", "system", "{}"),
                ("component:A", "A", "component", "part:first", '{"responsibilities":["Do."]}'),
                ("component:B", "B", "component", "part:second", '{"responsibilities":["Do."]}'),
                (inside, "inside", "module", "component:A", "{}"),
                (outside, "outside", "module", "component:B", "{}"),
                (f, "inside.f", "function", inside, json.dumps(signature)),
                (g, "outside.g", "function", outside, "{}"),
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) VALUES (?,?,?,?,?,?)",
            [
                ("req", "component:A", "component:B", "requires", "declared", "{}"),
                ("site", f, g, "call", "resolved", '{"expression":"g()"}'),
            ],
        )
    replies = {"system": query(path, tmp_path, "map", {"parent": "system", "limit": "50"})}
    scopes = [item["id"] for item in replies["system"]["items"] if item.get("has_children")]
    for number, scope in enumerate(scopes):
        for view in ("components", "modules", "hierarchy"):
            args = {"parent": scope, "view": view, "limit": "50"}
            replies[f"{number}-{view}"] = query(path, tmp_path, "map", args)
    module = {"parent": 'module@["first","inside"]', "view": "hierarchy", "limit": "50"}
    replies["symbols"] = query(path, tmp_path, "map", module)
    return replies


def _scene(tmp_path: Path, native_schema: str) -> dict:
    replies = _replies(tmp_path, native_schema)
    return copy.deepcopy(next(r for r in replies.values() if r["edges"] and r["items"]))


def _errors(reply: dict) -> list[str]:
    return [f"{list(error.path)} {error.message[:90]}" for error in VALIDATOR.iter_errors(reply)]


def test_the_schema_is_valid_and_the_real_replies_match_it(
    tmp_path: Path, native_schema: str
) -> None:
    jsonschema.Draft7Validator.check_schema(SCHEMA)
    replies = _replies(tmp_path, native_schema)
    for name, reply in replies.items():
        assert _errors(reply) == [], name
    kinds = {item["kind"] for reply in replies.values() for item in reply["items"]}
    assert "function" in kinds and kinds & STRUCTURAL_KINDS
    assert any(edge["kind"] == "requires" for r in replies.values() for edge in r["edges"])


def test_a_structural_node_or_edge_never_carries_a_removed_key(
    tmp_path: Path, native_schema: str
) -> None:
    for reply in _replies(tmp_path, native_schema).values():
        for node in (n for key in ("items", "groups", "stubs", "scope_chain") for n in reply[key]):
            if node["kind"] in STRUCTURAL_KINDS:
                assert not REMOVED & node.keys(), node["id"]
        for edge in reply["edges"]:
            assert not REMOVED & edge.keys(), edge["id"]


def test_the_declared_keys_of_the_python_types_equal_the_schema() -> None:
    definitions = SCHEMA["definitions"]
    for typed, name in ((MapNode, "MapItem"), (ScopedEdge, "MapEdge")):
        schema = definitions[name]
        assert set(typed.__annotations__) == set(schema["properties"]), name
        assert typed.__required_keys__ == set(schema["required"]), name
    assert set(definitions["MapItem"]["properties"]["kind"]["enum"]) == STRUCTURAL_KINDS


@pytest.mark.parametrize(
    ("label", "mutate"),
    [
        ("a dropped required key", lambda r: r.pop("next_cursor")),
        ("a required nullable key that is absent", lambda r: r.pop("coverage")),
        ("a wrong type", lambda r: r.__setitem__("total", "x")),
        ("an unknown top-level key", lambda r: r.__setitem__("surprise", 1)),
        ("a null declared_uml (omittable only)", lambda r: r.__setitem__("declared_uml", None)),
        ("a missing scope class", lambda r: r["scope_counts"].pop("external")),
        ("a bad origin", lambda r: r["edges"][0].__setitem__("origin", "guess")),
        ("a removed key on an edge", lambda r: r["edges"][0].__setitem__("facts", [])),
        ("a removed key on a node", lambda r: r["items"][0].__setitem__("exact_modules", [])),
    ],
)
def test_a_reply_that_breaks_the_schema_is_rejected(
    tmp_path: Path, native_schema: str, label: str, mutate: object
) -> None:
    reply = _scene(tmp_path, native_schema)
    assert _errors(reply) == []
    mutate(reply)  # type: ignore[operator]
    assert _errors(reply), label


def test_null_and_absent_are_different_things(tmp_path: Path, native_schema: str) -> None:
    reply = _scene(tmp_path, native_schema)
    reply["total"] = None
    reply["module_total"] = None
    reply.pop("declared_uml", None)
    assert _errors(reply) == []


def test_a_symbol_reply_with_a_non_string_kind_is_rejected(
    tmp_path: Path, native_schema: str
) -> None:
    reply = copy.deepcopy(_replies(tmp_path, native_schema)["symbols"])
    symbols = [item for item in reply["items"] if item["kind"] not in STRUCTURAL_KINDS]
    assert symbols and _errors(reply) == []
    symbols[0]["kind"] = 5  # `not: enum` alone accepts it, and the generated type is an object
    assert _errors(reply)
