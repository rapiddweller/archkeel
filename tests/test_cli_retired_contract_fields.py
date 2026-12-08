# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The CLI refuses contract fields that do not enforce an architecture decision."""

import json
from pathlib import Path

import pytest
from corpus_support import case, materialized
from jsonschema import Draft202012Validator
from test_cli_core_only_scan import command

ROOT = Path(__file__).parents[1]


# E-runtime is a marker-6 tree now: the 3.x schema check below applies to F-architecture only.
@pytest.mark.parametrize("fixture", ["F-architecture"])
def test_migrated_fixture_loads(core_binary: Path, fixture: str) -> None:
    with materialized(case(f"fixture/{fixture}")) as root:
        contract = root / (
            "architecture-contract.json"
            if fixture == "F-architecture"
            else "docs/architecture/architecture-contract.json"
        )
        schema = ROOT / (
            "schema/architecture-contract-3.17.schema.json"
            if fixture == "F-architecture"
            else "schema/architecture-contract.schema.json"
        )
        assert Draft202012Validator(json.loads(schema.read_text())).is_valid(
            json.loads(contract.read_text())
        )
        done = command(core_binary, root, "--json")
    result = json.loads(done.stdout)
    assert not result.get("refusal"), result
    assert result.get("frame"), result


@pytest.mark.parametrize(
    ("field", "component"),
    [
        ("role", True),
        ("namespace", True),
        ("capability_id", True),
        ("spot_owners", False),
        ("paths", False),
        ("modules", False),
        ("public_commands", False),
        ("review_scopes", False),
        ("capabilities", False),
    ],
)
def test_retired_field_is_refused_by_the_cli(
    core_binary: Path, field: str, component: bool
) -> None:
    with materialized(case("fixture/F-architecture")) as root:
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text())
        target = contract["components"][0] if component else contract["declarations"]
        target[field] = "retired" if component else []
        schema = json.loads((ROOT / "schema/architecture-contract-3.17.schema.json").read_text())
        assert not Draft202012Validator(schema).is_valid(contract)
        path.write_text(json.dumps(contract))
        done = command(core_binary, root, "--json")
    assert done.returncode == 2, done.stdout + done.stderr
    assert f"{field}: removed in 5.0;" in done.stdout + done.stderr
