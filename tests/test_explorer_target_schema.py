# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check real Target replies against the map schema (AD-3419).

The `declared_uml` of a reply comes from the contract, so the schema must not be narrower
than its grammar.
"""

import json
from pathlib import Path

import jsonschema
import pytest
from studio_dataset import marker_6_documents, publish_target_tree

from archkeel.explorer.query.dispatch import query

SCHEMA = json.loads(
    (Path(__file__).parents[1] / "schema" / "studio-map-page.schema.json").read_text("utf-8")
)
VALIDATOR = jsonschema.Draft7Validator(SCHEMA)


def _marker_6_with_every_optional_key() -> dict[str, dict]:
    """A marker-6 tree whose UML carries keys beyond the ones that the schema names."""
    uml = {
        "schema_version": "1.3.0",
        "entities": [
            {
                "id": "thing",
                "kind": "class",
                "qualified_name": "shop.Thing",
                "language": "python",
                "presence": "planned",
                "modifiers": ["static"],
                "responsibilities": ["Represent a thing."],
                "provenance": ["design.md"],
            },
            {
                "id": "submit",
                "kind": "function",
                "qualified_name": "shop.submit",
                "language": "python",
                "presence": "planned",
                "responsibilities": ["Submit an order."],
                "provenance": ["design.md"],
            },
        ],
        "relationships": [
            {
                "id": "relation",
                "kind": "references",
                "source_id": "submit",
                "target_id": "thing",
                "expression": "submit(thing)",
                "provenance": ["design.md"],
            }
        ],
    }
    node = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "responsibilities": ["Sell orders."],
        "forbidden_responsibilities": [],
        "declarations": {"uml": uml},
    }
    return {".archkeel.json": node}


@pytest.mark.parametrize("name", ["marker-6-uml", "marker-6"])
def test_a_real_target_reply_is_valid_against_the_map_schema(
    tmp_path: Path, core_binary: Path, name: str
) -> None:
    documents = (
        _marker_6_with_every_optional_key() if name == "marker-6-uml" else marker_6_documents()
    )
    try:
        snapshot = publish_target_tree(tmp_path, documents, core_binary)
    except Exception as error:
        pytest.fail(repr(getattr(error, "issues", error)))
    scene = query(snapshot, tmp_path, "map", {})
    assert [error.message for error in VALIDATOR.iter_errors(scene)] == []
    if name == "marker-6-uml":
        # The projection is the contract's own UML, key for key.
        assert scene["declared_uml"] == documents[".archkeel.json"]["declarations"]["uml"]
