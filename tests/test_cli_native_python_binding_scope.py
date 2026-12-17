# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-3930: a foreign contract type holds only the rules that read it."""

import json
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_core_only_scan import command
from test_cli_native_python_indirect import forbid

FRAME = {"kind": "opaque", "name": "Frame", "binding": "pandas:DataFrame"}


@pytest.mark.parametrize(("bound", "extra"), [(False, False), (True, False), (True, True)])
def test_local_evidence(release_core: Path, tmp_path: Path, bound: bool, extra: bool) -> None:
    rules = [
        *forbid(target="app.other"),
        rule("CONSTRUCT", "forbidden_construct", source="app", constructs=["getattr"]),
        rule("PEERS", "sibling_isolation", members=["app.client", "app.other"]),
        rule("EXTERNAL", "complete_external_scope", source="app"),
        rule("LAYERS", "layer_order", layers=["core", "edge"], components=["client", "other"]),
        rule("CYCLES", "no_component_cycles"),
        rule(
            "SCOPE",
            "external_dependency_scope",
            dependency="requests",
            allowed_sources=["app.client"],
        ),
        rule(
            "SIZE",
            "limit",
            metric="physical_lines",
            unit="file",
            source={"include": ["src/**"]},
            max=50,
        ),
        rule("ASSIGN", "complete_assignment", source="app"),
    ]
    project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/client/__init__.py": "import requests\n",
            "src/app/other/__init__.py": "",
            **({"src/app/extra.py": "VALUE = True\n"} if extra else {}),
        },
        rules=[
            *rules,
            rule("LAYOUT", "root_layout", root="app", allowed_children=["app.client", "app.other"]),
        ],
        nodes={
            "src/app/client": node("client", layer="edge", types=[FRAME] if bound else []),
            "src/app/other": node("other", layer="core"),
        },
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    for spec in rules:
        assert frame["rules"][spec["id"]] == [spec["kind"], "PASS"], frame["rule_holds"]
    assert frame["rules"]["LAYOUT"] == ["root_layout", "FAIL" if extra else "PASS"]


@pytest.mark.parametrize(
    "source",
    [
        "import pandas\n",
        "import pandas as pd\n",
        "from pandas import DataFrame as Frame\n__all__ = ['Frame']\n",
    ],
)
def test_bound_package_import(release_core: Path, tmp_path: Path, source: str) -> None:
    compile(source, "client.py", "exec")
    project(
        tmp_path,
        "python",
        {"src/app/__init__.py": "", "src/app/client/__init__.py": source},
        rules=forbid(target="pandas"),
        nodes={"src/app/client": node("client", types=[FRAME])},
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


def test_bound_package_through_facade(release_core: Path, tmp_path: Path) -> None:
    files = {
        "src/app/__init__.py": "",
        "src/app/client/__init__.py": "from app.facade import Frame\n",
        "src/app/facade.py": "from pandas import DataFrame as Frame\n",
    }
    for path, text in files.items():
        compile(text, path, "exec")
    project(
        tmp_path,
        "python",
        files,
        rules=forbid(target="pandas", indirect=True),
        nodes={"src/app/client": node("client", types=[FRAME])},
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["FORBID"][1] == "FAIL", frame


def test_type_evidence_is_missing(release_core: Path, tmp_path: Path) -> None:
    source = "from pandas import DataFrame\ndef read() -> DataFrame: ...\n"
    compile(source, "provider.py", "exec")
    project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/provider/__init__.py": source,
            "src/app/client/__init__.py": "",
        },
        rules=[rule("REQ", "complete_requires"), rule("SIG", "signature_conformity")],
        nodes={
            "src/app/provider": node(
                "provider",
                types=[FRAME],
                provides=[
                    {
                        "id": "api",
                        "operations": [
                            {
                                "name": "read",
                                "binding": "app.provider:read",
                                "signature": {"parameters": [], "returns": "Frame"},
                            }
                        ],
                    }
                ],
            ),
            "src/app/client": node(
                "client",
                requires=[
                    {
                        "component": "provider",
                        "through": ["api.read"],
                        "rationale": "Read the frame.",
                    }
                ],
            ),
        },
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    for name in ("REQ", "SIG"):
        assert frame["rules"][name][1] == "UNKNOWN", frame
        assert any("pandas" in hold["reason"] for hold in frame["rule_holds"][name])
