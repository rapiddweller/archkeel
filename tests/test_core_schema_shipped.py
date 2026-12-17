# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check shipped schemas against real frames and the JSON schema oracle."""

from __future__ import annotations

import copy
import json
import subprocess
from pathlib import Path

import pytest
from contract_projects import project
from schema_oracle import CONTRACT, CONTRACT_NODE, FRAME, REFUSAL, validator

from archkeel.exchange import core_frame, core_json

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
    frame_oracle = validator(FRAME)
    frame_oracle.validate(frame)

    def read(document: dict[str, object]) -> object:
        return core_frame.read_frame(
            json.dumps({"frame": document}).encode(), 0, scan=True, require_protocol=True
        )

    read(frame)
    with pytest.raises(core_json.CoreError, match="protocol"):
        read({**frame, "protocol": "archkeel-core-frame-1"})
    with pytest.raises(core_json.CoreError, match="protocol"):
        read({k: v for k, v in frame.items() if k != "protocol"})

    from verification_literals import finding

    legacy_frame = copy.deepcopy(frame)
    legacy_frame["verification"]["findings"] = [finding("R", "a", "b")]
    frame_oracle.validate(legacy_frame)

    for mutated in (
        {**frame, "unexpected_field": 1},
        {k: v for k, v in frame.items() if k != "status"},
        {**frame, "status": "wrong"},
        {**frame, "results": [{"not": "a row"}]},
    ):
        assert not frame_oracle.is_valid(mutated)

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
    contract_oracle = validator(CONTRACT)
    contract_oracle.validate(contract)
    assert not contract_oracle.is_valid({**contract, "extra": True})


def test_shipped_refusal_and_node_schemas_match_jsonschema_oracle() -> None:
    refusal_oracle = validator(REFUSAL)
    valid_refusal = {
        "protocol": "archkeel-core-refusal-1",
        "kind": "parse_work_limit",
        "subject": "src/big.py",
        "reason": "too deep",
    }
    refusal_oracle.validate(valid_refusal)
    for bad in (
        {**valid_refusal, "kind": "unknown"},
        {**valid_refusal, "extra": 1},
        {k: v for k, v in valid_refusal.items() if k != "reason"},
    ):
        assert not refusal_oracle.is_valid(bad)

    for path, def_name in (
        (ROOT / ".archkeel.json", "RootNode"),
        (ROOT / "src/archkeel/.archkeel.json", "ChildNode"),
    ):
        node = json.loads(path.read_text(encoding="utf-8"))
        oracle = validator(CONTRACT_NODE, def_name)
        oracle.validate(node)
        assert not oracle.is_valid({**node, "unexpected_key": True})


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

    oracle = validator(FRAME, "Finding")
    legacy = finding("R", "a", "b")
    assert oracle.is_valid(legacy)
    assert oracle.is_valid(legacy | {"fact_ids": ["IMP-1"]})
    assert not oracle.is_valid(legacy | {"fact_ids": [1]})
