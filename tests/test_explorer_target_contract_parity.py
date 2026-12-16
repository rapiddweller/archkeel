# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that the contract decoder retains every generated schema property."""

import json
from dataclasses import asdict
from pathlib import Path

import pytest

from archkeel.explorer.publish import target as core_target


def _sample(schema, root, path):
    if "$ref" in schema:
        return _sample(root["$defs"][schema["$ref"].split("/")[-1]], root, path)
    if "anyOf" in schema:
        return _sample(schema["anyOf"][0], root, path)
    if "oneOf" in schema:
        return _sample(schema["oneOf"][0], root, path)
    if "const" in schema:
        return schema["const"]
    if "enum" in schema:
        return schema["enum"][0]
    kind = schema.get("type")
    if isinstance(kind, list):
        kind = next(item for item in kind if item != "null")
    if kind == "object":
        properties = schema.get("properties", {})
        if not properties:
            extra = schema.get("additionalProperties", {})
            if isinstance(extra, dict) and "$ref" in extra:
                return {"node/.archkeel.json": _sample(extra, root, path)}
            return {"node/.archkeel.json": "b" * 64}
        return {key: _sample(value, root, f"{path}_{key}") for key, value in properties.items()}
    if kind == "array":
        return [_sample(schema["items"], root, f"{path}_item")]
    if kind == "string":
        return "a" * 64 if path.endswith("_revision_digest") else f"v_{path}"
    if kind == "boolean":
        return not path.endswith("_dirty")
    if kind == "integer":
        return sum(index * ord(char) for index, char in enumerate(path, 1))
    raise AssertionError(f"unhandled schema form: {schema}")


def test_behavioral_contract_decoder_preserves_every_schema_property(tmp_path, monkeypatch):
    path = Path(__file__).parents[1] / "schema/archkeel-core-contract-2.schema.json"
    schema = json.loads(path.read_text())
    document = _sample(schema, schema, "contract")
    issue = document["issues"][0]
    document["issues"] = []

    def exchange(*_args, **_kwargs):
        return json.dumps(document).encode(), 0

    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    decoded = core_target.read_contract(tmp_path, Path("/core"))
    actual = json.loads(json.dumps(asdict(decoded)))
    # Outcome selects the result type. Issues are empty for a completed result.
    consumed = {
        "schema_version": "response version",
        "outcome": "selects completed or refused",
        "issues": "empty on completion",
        "document_revision": "decoded by core_contract.py for the contract edit flow",
        "document_revision_error": "decoded by core_contract.py for the contract edit flow",
    }
    expected = {key: value for key, value in document.items() if key not in consumed}
    assert actual == expected

    document["outcome"] = "refused"
    document["revision"] = None
    document["issues"] = [issue]
    document["components"] = []
    document["requires"] = []
    document["rules"] = []
    document["layers"] = []
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path, Path("/core"))
    assert json.loads(json.dumps(refused.value.issues)) == [issue]
