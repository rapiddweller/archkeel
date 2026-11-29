# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1730: exercise the closed scalar proof through the linked Python collector."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest
from boundary_types_plants import Plant
from boundary_types_sources import RULE, project
from test_cli_core_only_scan import command

FACADE = "from app.values import VALUE\n__all__ = ['VALUE']\n"
VALUE = "VALUE: str = 'columns'\n__all__ = ['VALUE']\n__all__\n"
WRITER = "import app.values as provider\n"
EXEC = "exec('pass', {})\n"


def execute(root: Path, code: str) -> None:
    subprocess.run(
        [sys.executable, "-I", "-B", "-c", f"import sys; sys.path.insert(0, '.'); {code}"],
        cwd=root,
        check=True,
    )


def gap_at(result: dict, cause: str, site: str) -> None:
    assert result["frame"]["rules"][RULE] == ["boundary_types", "UNKNOWN"]
    assert any(
        row["kind"] == "boundary_type_position"
        and f": {cause}:" in row["reason"]
        and site in row["reason"]
        for row in result["gaps"]
    ), result["gaps"]


@pytest.mark.parametrize("literal", ["'columns'", "3", "2.5", "True", "b'columns'"])
def test_literal_export_from_withheld_module_passes(
    release_core: Path, tmp_path: Path, literal: str
) -> None:
    source = VALUE.replace("'columns'", literal)
    root = project(tmp_path / "p", Plant(FACADE, "PASS", {"values.py": source}))
    execute(root, f"from app.api import VALUE; assert VALUE == {literal}")
    result = json.loads(command(release_core, root, "--json").stdout)
    assert result["frame"]["rules"][RULE] == ["boundary_types", "PASS"], result["gaps"]


@pytest.mark.parametrize(
    ("facade_suffix", "value_suffix", "writer", "check", "cause", "site"),
    [
        (
            "",
            "if __debug__:\n    VALUE = lambda: 1\n",
            "",
            "from app.api import VALUE; assert VALUE() == 1",
            "source_binding_not_unique",
            "app/values.py:1",
        ),
        (
            "",
            "VALUE = 2\n",
            "",
            "from app.api import VALUE; assert VALUE == 2",
            "source_binding_not_unique",
            "app/values.py:1",
        ),
        (
            "",
            "",
            WRITER + "provider.VALUE = 2\n",
            "import app.writer; from app.api import VALUE; assert VALUE == 2",
            "scalar_attribute_write",
            "app/writer.py:2",
        ),
        (
            "",
            "",
            WRITER + "setattr(provider, 'VALUE', 2)\n",
            "import app.writer; from app.api import VALUE; assert VALUE == 2",
            "scalar_attribute_write",
            "app/writer.py:2",
        ),
        (
            "",
            "",
            WRITER + "vars(provider)['VALUE'] = 2\n",
            "import app.writer; from app.api import VALUE; assert VALUE == 2",
            "scalar_namespace_write",
            "app/writer.py:2",
        ),
        (
            "",
            "",
            WRITER + "provider.__dict__['VALUE'] = 2\n",
            "import app.writer; from app.api import VALUE; assert VALUE == 2",
            "scalar_namespace_write",
            "app/writer.py:2",
        ),
        (
            "def __getattr__(name: str) -> int:\n    return 2\n",
            "",
            "",
            "import app.api; assert app.api.other == 2",
            "scalar_module_getattr",
            "app/api.py:3",
        ),
        (
            "",
            "",
            WRITER + "del provider.VALUE\n",
            "import app.writer; assert not hasattr(app.writer.provider, 'VALUE')",
            "scalar_attribute_write",
            "app/writer.py:2",
        ),
    ],
)
def test_rebinding_and_module_hooks_block_scalar_admission(
    release_core: Path,
    tmp_path: Path,
    facade_suffix: str,
    value_suffix: str,
    writer: str,
    check: str,
    cause: str,
    site: str,
) -> None:
    files = {"values.py": VALUE + value_suffix, "writer.py": writer}
    root = project(tmp_path / "p", Plant(FACADE + facade_suffix, "OPEN", files))
    execute(root, check)
    result = json.loads(command(release_core, root, "--json").stdout)
    gap_at(result, cause, site)


@pytest.mark.parametrize("declared", [False, True])
def test_exec_requires_a_matched_declaration(
    release_core: Path, tmp_path: Path, declared: bool
) -> None:
    root = project(tmp_path / "p", Plant(FACADE, "OPEN", {"values.py": VALUE + EXEC}))
    execute(root, "from app.api import VALUE; assert VALUE == 'columns'")
    if declared:
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text())
        contract["schema_version"] = "3.20.0"
        contract["declarations"] = {
            "trojan_horse_reach": [
                {
                    "id": "D-EXEC",
                    "module": "app.values",
                    "trojan_horse": "exec",
                    "line": 4,
                    "loads": [],
                    "changes": [],
                    "rationale": "The code does not change a product binding.",
                    "provenance": ["docs/p.md"],
                }
            ]
        }
        path.write_text(json.dumps(contract))
    result = json.loads(command(release_core, root, "--json").stdout)
    if declared:
        frame = result["frame"]
        assert frame["rules"][RULE] == ["boundary_types", "PASS"], result["gaps"]
        assert any("D-EXEC" in site for site in frame["assumed"][RULE])
    else:
        gap_at(result, "scalar_residual_effect", "app/values.py:4")


def test_computed_import_leaves_a_wide_effect(release_core: Path, tmp_path: Path) -> None:
    source = "from importlib import import_module\nname = 'app.values'\nimport_module(name)\n"
    root = project(tmp_path / "p", Plant(FACADE, "OPEN", {"values.py": VALUE, "writer.py": source}))
    execute(root, "import app.writer; from app.api import VALUE; assert VALUE == 'columns'")
    result = json.loads(command(release_core, root, "--json").stdout)
    gap_at(result, "scalar_residual_effect", "app/writer.py:3")


def test_unbounded_implicit_call_keeps_the_proof_open(release_core: Path, tmp_path: Path) -> None:
    source = (
        "class Rebind:\n"
        "    def __bool__(self):\n"
        "        import app.values as provider\n"
        "        provider.VALUE = 2\n"
        "        return True\n"
        "if Rebind():\n"
        "    pass\n"
    )
    root = project(tmp_path / "p", Plant(FACADE, "OPEN", {"values.py": VALUE, "writer.py": source}))
    execute(root, "import app.writer; from app.api import VALUE; assert VALUE == 2")
    result = json.loads(command(release_core, root, "--json").stdout)
    gap_at(result, "scalar_opaque_code", "app/writer.py:1")


@pytest.mark.parametrize(("first", "last"), [(1, 2), (2, 1)])
def test_competing_candidates_hold_in_both_orders(
    release_core: Path, tmp_path: Path, first: int, last: int
) -> None:
    source = f"VALUE = {first}\nVALUE = {last}\n__all__ = ['VALUE']\n__all__\n"
    root = project(tmp_path / "p", Plant(FACADE, "OPEN", {"values.py": source}))
    execute(root, f"from app.api import VALUE; assert VALUE == {last}")
    result = json.loads(command(release_core, root, "--json").stdout)
    gap_at(result, "source_binding_not_unique", "app/values.py:1")


@pytest.mark.parametrize("hops", [8, 9])
def test_scalar_route_has_a_hop_cap(release_core: Path, tmp_path: Path, hops: int) -> None:
    files = {f"hop{i}.py": f"from app.hop{i + 1} import VALUE\n" for i in range(hops - 1)}
    files[f"hop{hops - 1}.py"] = VALUE
    root = project(tmp_path / "p", Plant(FACADE.replace("values", "hop0"), "OPEN", files))
    execute(root, "from app.api import VALUE; assert VALUE == 'columns'")
    result = json.loads(command(release_core, root, "--json").stdout)
    if hops == 8:
        assert result["frame"]["rules"][RULE] == ["boundary_types", "PASS"], result["gaps"]
    else:
        gap_at(result, "route_hop_limit", "app/hop6.py:1")
