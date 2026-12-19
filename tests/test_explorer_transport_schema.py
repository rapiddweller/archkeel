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
from store_fixture import populate, publish_snapshot

from archkeel.explorer.map.nodes import MapNode, StructuralKind
from archkeel.explorer.map.relations import ScopedEdge
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity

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


def _topology() -> dict:
    shape = {"shape": "primitive", "text": "int", "name": "int"}
    visibility = {"kind": "public", "basis": "declared", "spelling": "pub"}
    symbol = {"kind": "function", "module": "inside", "evidence_ids": []}
    return {
        "version": 1,
        "system_parts": [{"id": "first", "title": "First"}, {"id": "second", "title": "Second"}],
        "components": [
            {"id": owner, "name": owner, "parent": None, "part": part, "responsibilities": ["Do."]}
            for owner, part in (("A", "first"), ("B", "second"))
        ],
        "layers": [{"part": "first", "layers": ["model"]}],
        "requires": [{"source": "A", "target": "B", "resolution": "declared"}],
        "modules": [
            {
                "name": name,
                "component": owner,
                "path": name + ".rs",
                "part": "first",
                "language": "rust",
            }
            for name, owner in (("inside", "A"), ("outside", "B"))
        ],
        "edges": [],
        "explorer": [
            {
                "part": "first",
                "language": "rust",
                "symbols": [
                    symbol
                    | {
                        "id": "f",
                        "qualified_name": "inside.f",
                        "visibility_detail": visibility,
                        "signature_complete": True,
                        "returns": "int",
                        "returns_shape": shape,
                        "parameters": [{"name": "a", "annotation": "int", "shape": shape}],
                    },
                    symbol | {"id": "g", "module": "outside", "qualified_name": "outside.g"},
                ],
                "calls": [
                    {
                        "id": "site",
                        "source_module": "inside",
                        "source_definition_id": "f",
                        "target_definition_id": "g",
                        "status": "resolved",
                        "expression": "g()",
                        "targets": ["outside.g"],
                        "evidence_ids": [],
                    }
                ],
            }
        ],
    }


def _replies(tmp_path: Path) -> dict[str, dict]:
    topology = _topology()

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path)

    path = tmp_path / "schema.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "contract", "tree"), build, "UNKNOWN")
    replies = {"system": query(path, tmp_path, "map", {"parent": "system", "limit": "50"})}
    scopes = [item["id"] for item in replies["system"]["items"] if item.get("has_children")]
    for number, scope in enumerate(scopes):
        for view in ("components", "modules", "hierarchy"):
            args = {"parent": scope, "view": view, "limit": "50"}
            replies[f"{number}-{view}"] = query(path, tmp_path, "map", args)
    module = {"parent": 'module@["first","inside"]', "view": "hierarchy", "limit": "50"}
    replies["symbols"] = query(path, tmp_path, "map", module)
    return replies


def _scene(tmp_path: Path) -> dict:
    replies = _replies(tmp_path)
    return copy.deepcopy(next(r for r in replies.values() if r["edges"] and r["items"]))


def _errors(reply: dict) -> list[str]:
    return [f"{list(error.path)} {error.message[:90]}" for error in VALIDATOR.iter_errors(reply)]


def test_the_schema_is_valid_and_the_real_replies_match_it(tmp_path: Path) -> None:
    jsonschema.Draft7Validator.check_schema(SCHEMA)
    replies = _replies(tmp_path)
    for name, reply in replies.items():
        assert _errors(reply) == [], name
    kinds = {item["kind"] for reply in replies.values() for item in reply["items"]}
    assert "function" in kinds and kinds & STRUCTURAL_KINDS
    assert any(edge["kind"] == "requires" for r in replies.values() for edge in r["edges"])


def test_a_structural_node_or_edge_never_carries_a_removed_key(tmp_path: Path) -> None:
    for reply in _replies(tmp_path).values():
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
    tmp_path: Path, label: str, mutate: object
) -> None:
    reply = _scene(tmp_path)
    assert _errors(reply) == []
    mutate(reply)  # type: ignore[operator]
    assert _errors(reply), label


def test_null_and_absent_are_different_things(tmp_path: Path) -> None:
    reply = _scene(tmp_path)
    reply["total"] = None
    reply["module_total"] = None
    reply.pop("declared_uml", None)
    assert _errors(reply) == []


def test_a_symbol_reply_with_a_non_string_kind_is_rejected(tmp_path: Path) -> None:
    reply = copy.deepcopy(_replies(tmp_path)["symbols"])
    symbols = [item for item in reply["items"] if item["kind"] not in STRUCTURAL_KINDS]
    assert symbols and _errors(reply) == []
    symbols[0]["kind"] = 5  # `not: enum` alone accepts it, and the generated type is an object
    assert _errors(reply)
