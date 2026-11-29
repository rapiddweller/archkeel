# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Import-time operations can change facts outside their written namespace (#2278)."""

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from test_cli_boundary_types import use_standard_library_premise
from test_cli_native_python_imports import RULE, component, project, rows, verdict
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
METHODS = """\
class Store:
    def page(self):
        return 'store'

class Other:
    def page(self):
        return 'other'
"""
OWNER = {
    **RULE,
    "id": "OWN-PAGE",
    "kind": "call_owner",
    "source": "app.client",
    "target": "app.service.Store.page",
    "exact_sources": ["app.service"],
}
PLACEMENT = {
    **RULE,
    "id": "PLACEMENT",
    "kind": "symbol_placement",
    "source": "app",
    "class_kinds": ["class", "enum"],
    "allowed_sources": ["app.service"],
}


def plant(kind: str, trigger: str, changed: bool) -> tuple[dict[str, Any], str, str, str, str]:
    def start(effect: str) -> str:
        return PATCH + TRIGGERS[trigger].format(effect=effect) if trigger != "quiet" else ""

    if kind == "protocol":
        base = "object" if changed else "typing.Protocol"
        startup = start(f"replace('typing.Protocol', {base})")
        return (
            PLACEHOLDER,
            "import typing\n" + startup + PROTOCOL,
            "",
            "from app.client import Reader; "
            "print(Reader.__bases__[0] is object and Reader().read() is None)",
            str(changed),
        )
    if kind == "owner":
        method = "Store.page" if changed else "Other.page"
        return (
            OWNER,
            "from app.service import Other\ndef run(): return Other().page()\n",
            METHODS + start(f"replace('app.service.Other.page', {method})"),
            "from app.client import run; print(run())",
            "store" if changed else "other",
        )
    factory = "make_enum" if changed else "keep"
    return (
        PLACEMENT,
        "def make(factory):\n    return factory('Hidden', 'A', module='app.client')\n",
        "from enum import Enum as make_enum\nfrom app.client import make\n"
        "def keep(name, values, module): return 1\n"
        + start(f"replace('app.client.Hidden', make({factory}), create=True)"),
        "from app import client, service; x = getattr(client, 'Hidden', 1); "
        "print(isinstance(x, type), getattr(x, '__module__', None))",
        "True app.client" if changed else "False None",
    )


@pytest.mark.parametrize("kind", ["protocol", "owner", "inventory"])
@pytest.mark.parametrize(
    ("trigger", "changed"),
    [("quiet", False), *((trigger, changed) for trigger in TRIGGERS for changed in (True, False))],
)
def test_import_time_effect_must_be_bounded(
    release_core: Path, tmp_path: Path, kind: str, trigger: str, changed: bool
) -> None:
    rule, client, service, witness, output = plant(kind, trigger, changed)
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
    if kind == "protocol":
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
