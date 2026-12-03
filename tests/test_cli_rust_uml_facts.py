# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rust UML imports need compiler facts, including when the import is absent."""

import json
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_fixture_matrix import FIXTURES

from tools.fixture_tree import fixture_tree


@pytest.mark.parametrize("configured", [False, True])
@pytest.mark.parametrize("has_import", [False, True])
def test_rust_uml_import_needs_compiler_facts(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    configured: bool,
    has_import: bool,
) -> None:
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    with fixture_tree(FIXTURES / "P-rust-story", None, None) as root:
        path = root / "uml-contract.json"
        contract = json.loads(path.read_text())
        for component in contract["components"]:
            component.pop("role", None)
        path.write_text(json.dumps(contract))
        if not has_import:
            path = root / "src/reservation.rs"
            path.write_text(
                path.read_text().replace(
                    "use crate::stock::available as check_stock;",
                    "use crate::has_stock as check_stock;",
                )
            )
        config = "archkeel-uml.toml" if configured else "archkeel-uml-unconfigured.toml"
        result = command(release_core, root, "--json", "--config", config, verb="report")
    assert result.returncode == 2, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    if not configured:
        assert envelope["outcome"] == "command_refused"
        assert "UML import relationships" in json.dumps(envelope["refusal"])
    else:
        assert envelope["outcome"] == "verdict"
        assert any(
            "type reach not allowed by the operator" in gap["reason"]
            for gap in envelope["frame"]["collection_gaps"]
        )
        uml = [
            value
            for key, value in envelope["frame"]["rules"].items()
            if key.startswith("UML-TARGET-")
        ]
        assert len(uml) == 1
        assert uml[0][1] == "UNKNOWN"
