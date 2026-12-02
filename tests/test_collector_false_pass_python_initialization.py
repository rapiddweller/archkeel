# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Import-time operations can change facts outside their written namespace (#2278)."""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_boundary_types import use_standard_library_premise
from test_cli_native_python_imports import component, project, rows, verdict
from test_cli_python_placeholder import PLACEHOLDER

PATCH = """\
from unittest.mock import _get_target, _patch

def replace(path, value, create=False):
    getter, name = _get_target(path)
    _patch(getter, name, value, None, create, None, None, None, {}).start()
"""

TRIGGERS = {
    "call": "{effect}\n",
    "comparison": (
        "class Trigger:\n    def __eq__(self, other):\n        {effect}\n"
        "        return False\nTrigger() == 0\n"
    ),
    "callback": (
        "def change():\n    {effect}\n"
        "def invoke(callback):\n    return callback()\ninvoke(change)\n"
    ),
    "descriptor": (
        "class Descriptor:\n    def __set_name__(self, owner, name):\n        {effect}\n"
        "class Host:\n    field = Descriptor()\n"
    ),
}

PROTOCOL = "from typing import Protocol\nclass Reader(Protocol):\n    def read(self): ...\n"


def plant(trigger: str, changed: bool) -> tuple[dict, str, str, str, str]:
    effect = f"replace('typing.Protocol', {'object' if changed else 'typing.Protocol'})"
    startup = PATCH + TRIGGERS[trigger].format(effect=effect) if trigger != "quiet" else ""
    return (
        PLACEHOLDER,
        "import typing\n" + startup + PROTOCOL,
        "",
        "from app.client import Reader; "
        "print(Reader.__bases__[0] is object and Reader().read() is None)",
        str(changed),
    )


@pytest.mark.parametrize(
    ("trigger", "changed"),
    [("quiet", False), *((trigger, changed) for trigger in TRIGGERS for changed in (True, False))],
)
def test_import_time_effect_must_be_bounded(
    release_core: Path, tmp_path: Path, trigger: str, changed: bool
) -> None:
    rule, client, service, witness, output = plant(trigger, changed)
    root = project(
        tmp_path,
        {"src/app/__init__.py": "", "src/app/client.py": client, "src/app/service.py": service},
        contract_rules=[rule],
    )
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.7.0"
    contract["components"] = [component("app", ["app"])]
    path.write_text(json.dumps(contract))
    use_standard_library_premise(root)
    live = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, 'src'); {witness}"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    )
    assert live.stdout.strip() == output
    result = verdict(release_core, root)
    expected = "PASS" if trigger == "quiet" else "UNKNOWN"
    assert rows(result)[rule["id"]] == expected, result["frame"]
