# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 14: unsupported Python rules are refused before collection."""

import json
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_native_python_imports import RULE, project


@pytest.mark.parametrize(
    "rule, guidance",
    [
        (
            {
                **RULE,
                "id": "PLACEMENT",
                "kind": "symbol_placement",
                "source": "app",
                "class_kinds": ["class"],
                "allowed_sources": ["app.service"],
            },
            "use component packages and exact_modules to declare module ownership",
        ),
        (
            {
                **RULE,
                "id": "OWNER",
                "kind": "call_owner",
                "source": "app.client",
                "target": "app.service.Store.page",
                "exact_sources": ["app.service"],
            },
            "use requires and public to restrict written dependencies across components",
        ),
    ],
    ids=["symbol-placement", "call-owner"],
)
def test_unsupported_python_rule_is_refused(
    release_core: Path, tmp_path: Path, rule: dict, guidance: str
) -> None:
    root = project(tmp_path, {"src/app/__init__.py": ""}, contract_rules=[rule])
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.26.0"
    path.write_text(json.dumps(contract))
    result = command(release_core, root, "--json")
    envelope = json.loads(result.stdout)
    assert result.returncode == 2
    assert f"rules[0] ({rule['id']}).kind {rule['kind']}: removed in 5.0" in str(
        envelope["refusal"]
    )
    assert guidance in str(envelope["refusal"])
    assert "frame" not in envelope
