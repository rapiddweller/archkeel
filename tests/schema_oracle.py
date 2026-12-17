# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The standard JSON-schema validator for the committed Core schemas (AD-596, amendment)."""

from __future__ import annotations

import json
from collections.abc import Mapping

import jsonschema

from archkeel.exchange.core_schema import schema_file

FRAME = "archkeel-core-frame-2.schema.json"
REFUSAL = "archkeel-core-refusal-1.schema.json"
CONTRACT = "archkeel-core-contract-2.schema.json"
CONTRACT_NODE = "archkeel-contract-6.schema.json"


def schema(name: str) -> Mapping[str, object]:
    """One committed schema, read from the file that the wheel ships."""
    return json.loads(schema_file(name).read_text(encoding="utf-8"))


def validator(name: str, definition: str | None = None) -> jsonschema.Draft202012Validator:
    """A Draft 2020-12 validator of a schema, or of one named definition of it."""
    root = schema(name)
    jsonschema.Draft202012Validator.check_schema(root)
    entry = (
        root if definition is None else {"$defs": root["$defs"], "$ref": f"#/$defs/{definition}"}
    )
    return jsonschema.Draft202012Validator(entry)
