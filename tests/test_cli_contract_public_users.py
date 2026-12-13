# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The unused-public rule reads the component interface, not every public name."""

from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import RULE, edit_json, project, rows, verdict


def publish(root: Path, public: list[str]) -> None:
    """The node `service` publishes each `module:name` entry as an operation, and each entry
    without a name as a module port. The node `client` publishes nothing."""
    operations = [
        {"name": entry.split(":")[1], "binding": entry} for entry in public if ":" in entry
    ]
    modules = [entry for entry in public if ":" not in entry]

    def change(node: dict[str, Any]) -> None:
        node.pop("modules", None)
        if modules:
            node["modules"] = modules
        if operations:
            node["provides"] = [{"id": "api", "operations": operations}]

    edit_json(root, "src/app/service/.archkeel.json", change)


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
    publish(root, public)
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
    publish(root, ["app.service:CAUSE_FIXES"])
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
    listed = ["app.service:real", "app.service:TABLE", "app.service:TITLE"]
    publish(root, listed)
    result = verdict(release_core, root)
    assert rows(result)["UNUSED"] == "FAIL"
    found = [row["target"] for row in result["frame"]["details"]["UNUSED"]]
    assert sorted(found) == sorted(listed)
