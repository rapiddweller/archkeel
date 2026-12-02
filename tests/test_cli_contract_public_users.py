# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The unused-public rule reads the component interface, not every public name."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_native_python_imports import RULE, project, rows, verdict


@pytest.mark.parametrize(
    ("public", "client", "unused", "boundary", "targets"),
    [
        (["app.service:listed"], "", "FAIL", "PASS", ["app.service:listed"]),
        (["app.service:listed"], "from app.service import listed\nlisted()\n", "PASS", "PASS", []),
        ([], "", "PASS", "PASS", []),
        ([], "from app.service import listed\nlisted()\n", "PASS", "FAIL", []),
        (["app.service"], "", "FAIL", "PASS", ["app.service:listed"]),
        (["app.service:missing"], "", "UNKNOWN", "PASS", []),
        (["app.service.missing"], "", "UNKNOWN", "PASS", []),
    ],
)
def test_contract_interface_users(
    release_core: Path,
    tmp_path: Path,
    public: list[str],
    client: str,
    unused: str,
    boundary: str,
    targets: list[str],
) -> None:
    files = {
        "src/app/__init__.py": "",
        "src/app/service.py": "def listed():\n    return 1\n\nlisted()\n",
        "src/app/client.py": client,
    }
    rules = [
        {**RULE, "id": "UNUSED", "kind": "unused_public", "source": "app.service"},
        {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"},
    ]
    root = project(tmp_path, files, contract_rules=rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.16.0"
    for component in contract["components"]:
        component["public"] = public if component["label"] == "service" else []
    path.write_text(json.dumps(contract))
    commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["UNUSED"] == unused
    assert rows(result)["BOUNDARY"] == boundary
    details = result["frame"].get("details", {}).get("UNUSED", [])
    assert sorted(row["target"] for row in details) == targets


def test_annotated_dictionary_is_a_listed_binding(release_core: Path, tmp_path: Path) -> None:
    files = {
        "src/app/__init__.py": "",
        "src/app/service.py": 'from typing import Final\nCAUSE_FIXES: Final = {"one": "fix"}\n',
        "src/app/client.py": "",
    }
    rules = [{**RULE, "id": "UNUSED", "kind": "unused_public", "source": "app.service"}]
    root = project(tmp_path, files, contract_rules=rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.16.0"
    for component in contract["components"]:
        component["public"] = ["app.service:CAUSE_FIXES"] if component["label"] == "service" else []
    path.write_text(json.dumps(contract))
    commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["UNUSED"] == "FAIL"
    assert [row["target"] for row in result["frame"]["details"]["UNUSED"]] == [
        "app.service:CAUSE_FIXES"
    ]


def test_listed_constants_and_reexports_are_stated(release_core: Path, tmp_path: Path) -> None:
    files = {
        "src/app/__init__.py": "",
        "src/app/core.py": "def real():\n    return 1\n",
        "src/app/service.py": (
            "from app.core import real\nfrom app.core import real as again\n"
            '__all__ = ["real", "TABLE"]\nTABLE = ("a", "b")\nTITLE = "t" + "u"\n'
        ),
        "src/app/client.py": "",
    }
    rules = [{**RULE, "id": "UNUSED", "kind": "unused_public", "source": "app.service"}]
    root = project(tmp_path, files, contract_rules=rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.16.0"
    listed = ["app.service:real", "app.service:TABLE", "app.service:TITLE"]
    for component in contract["components"]:
        component["public"] = listed if component["label"] == "service" else []
    path.write_text(json.dumps(contract))
    commit_tree(root)
    result = verdict(release_core, root)
    assert rows(result)["UNUSED"] == "FAIL"
    found = [row["target"] for row in result["frame"]["details"]["UNUSED"]]
    assert sorted(found) == sorted(listed)
