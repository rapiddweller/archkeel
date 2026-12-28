# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 14: Python boundary types are refused before collection."""

import json
from pathlib import Path

from test_cli_core_only_scan import command
from test_cli_native_python_imports import RULE, project


def test_python_boundary_types_are_refused(release_core: Path, tmp_path: Path) -> None:
    rule = {**RULE, "id": "API-TYPES", "kind": "boundary_types", "source": "app"}
    root = project(tmp_path, {"src/app/__init__.py": ""}, contract_rules=[rule])
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    path.write_text(json.dumps(contract))
    result = command(release_core, root, "--json")
    envelope = json.loads(result.stdout)
    assert result.returncode == 2
    assert "rules[0] (API-TYPES).kind boundary_types: removed in 5.0" in str(envelope["refusal"])
    assert "use public to declare the interface and a type checker to check its types" in str(
        envelope["refusal"]
    )
    assert "frame" not in envelope
