# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check shipped schemas against real frames and the JSON schema oracle."""

from __future__ import annotations

import copy
import json
import subprocess
from pathlib import Path

import jsonschema
import pytest
from v6_projects import project

from archkeel.cli import core_frame, core_json, core_schema

ROOT = Path(__file__).resolve().parents[1]


def test_real_core_frame_and_contract_match_jsonschema_oracle(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(
        tmp_path,
        "python",
        {"src/app/__init__.py": "", "src/app/a.py": "X = 1\n", "AD-1.md": "# AD-1\n"},
        rules=[
            {
                "id": "NO-CYCLES",
                "kind": "no_component_cycles",
                "rationale": "Keep components acyclic.",
                "decided_by": "architect",
                "provenance": ["AD-1.md"],
            }
        ],
    )
    scan_req = {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(root),
        "config": "archkeel.toml",
    }
    scan = subprocess.run(
        [str(release_core), "scan"],
        input=json.dumps(scan_req),
        text=True,
        capture_output=True,
        check=False,
    )
    assert scan.returncode == 0, scan.stderr
    frame = json.loads(scan.stdout, object_pairs_hook=core_json.unique_fields)["frame"]
    frame_schema = core_schema._schema("archkeel-core-frame-2.schema.json")
    frame_oracle = jsonschema.Draft202012Validator(frame_schema)
    core_schema.check_frame(frame)
    frame_oracle.validate(frame)

    from verification_literals import finding

    legacy_frame = copy.deepcopy(frame)
    legacy_frame["verification"]["findings"] = [finding("R", "a", "b")]
    core_schema.check_frame(legacy_frame)
    frame_oracle.validate(legacy_frame)

    for mutated, expected_fragment in (
        ({**frame, "unexpected_field": 1}, "unexpected_field"),
        ({k: v for k, v in frame.items() if k != "status"}, "status"),
        ({**frame, "status": "wrong"}, "status"),
        ({**frame, "results": [{"not": "a row"}]}, "results"),
    ):
        assert not frame_oracle.is_valid(mutated)
        with pytest.raises(core_json.CoreError, match=expected_fragment):
            core_schema.check_frame(mutated)

    contract_req = {
        "protocol": "archkeel-core-scan-2",
        "mode": "contract_v2",
        "root": str(root),
        "config": "archkeel.toml",
        "discover_root": False,
    }
    contract_run = subprocess.run(
        [str(release_core), "scan"],
        input=json.dumps(contract_req),
        text=True,
        capture_output=True,
        check=False,
    )
    assert contract_run.returncode == 0, contract_run.stderr
    contract = json.loads(contract_run.stdout, object_pairs_hook=core_json.unique_fields)
    contract_schema = core_schema._schema("archkeel-core-contract-2.schema.json")
    contract_oracle = jsonschema.Draft202012Validator(contract_schema)
    core_schema.check_contract(contract)
    contract_oracle.validate(contract)
    bad_contract = {**contract, "extra": True}
    assert not contract_oracle.is_valid(bad_contract)
    with pytest.raises(core_json.CoreError, match="extra"):
        core_schema.check_contract(bad_contract)


def test_shipped_refusal_and_node6_schemas_match_jsonschema_oracle() -> None:
    refusal_schema = core_schema._schema("archkeel-core-refusal-1.schema.json")
    refusal_oracle = jsonschema.Draft202012Validator(refusal_schema)
    valid_refusal = {
        "protocol": "archkeel-core-refusal-1",
        "kind": "parse_work_limit",
        "subject": "src/big.py",
        "reason": "too deep",
    }
    core_schema.check_refusal(valid_refusal)
    refusal_oracle.validate(valid_refusal)
    for bad in (
        {**valid_refusal, "kind": "unknown"},
        {**valid_refusal, "extra": 1},
        {k: v for k, v in valid_refusal.items() if k != "reason"},
    ):
        assert not refusal_oracle.is_valid(bad)
        with pytest.raises(core_json.CoreError):
            core_schema.check_refusal(bad)

    node6_schema = core_schema._schema("archkeel-contract-6.schema.json")
    for path, is_root, def_name in (
        (ROOT / ".archkeel.json", True, "RootNode"),
        (ROOT / "src/archkeel/.archkeel.json", False, "ChildNode"),
    ):
        node = json.loads(path.read_text(encoding="utf-8"))
        oracle = jsonschema.Draft202012Validator(
            {"$defs": node6_schema["$defs"], "$ref": f"#/$defs/{def_name}"}
        )
        core_schema.check_node6(node, root=is_root)
        oracle.validate(node)
        bad_node = copy.deepcopy(node)
        bad_node["unexpected_key"] = True
        assert not oracle.is_valid(bad_node)
        with pytest.raises(core_json.CoreError, match="unexpected_key"):
            core_schema.check_node6(bad_node, root=is_root)


def test_unique_fields_and_malformed_or_truncated_json_frames() -> None:
    assert core_json.unique_fields([]) == {}
    assert core_json.unique_fields([("a", 1), ("b", 2)]) == {"a": 1, "b": 2}
    with pytest.raises(core_json.CoreError, match="repeats the key 'a'"):
        core_json.unique_fields([("a", 1), ("b", 2), ("a", 3), ("b", 4)])
    with pytest.raises(core_json.CoreError, match="repeats the key 'k'"):
        json.loads('{"outer": {"k": 1, "k": 2}}', object_pairs_hook=core_json.unique_fields)
    for broken in (b"", b"{", b'{"schema": "archkeel-core-frame-2",', b'{"a": 1, "a": 2}'):
        with pytest.raises(core_json.CoreError):
            core_frame.read_frame(broken, 0)


def test_legacy_finding_without_fact_ids_fits_frame_schema() -> None:
    from verification_literals import finding

    schema = core_schema._schema("archkeel-core-frame-2.schema.json")
    legacy = finding("R", "a", "b")
    definition = schema["$defs"]["Finding"]
    assert core_schema._problem(legacy, definition, schema, "finding") is None
    assert (
        core_schema._problem(legacy | {"fact_ids": ["IMP-1"]}, definition, schema, "finding")
        is None
    )
    assert (
        core_schema._problem(legacy | {"fact_ids": [1]}, definition, schema, "finding") is not None
    )
