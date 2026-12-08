# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2240: only the real `sys.modules` is the import table of the typing and class proofs.

A local dict or an attribute that is named `modules` is no import table. A write to the real
table, also through an alias, a parameter, a replaced table or a call, withholds the proof that
`BOX = Box()` is no module. Each withholding plant also runs under CPython and writes the real
table.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, RULE, project, verdict

KEY = "archkeel_probe_2240"
SERVICE = "class Box:\n    pass\n\n\nBOX = Box()\n"
FILES = {**BASE, "src/app/client.py": "from app.service import BOX\n\nprint(BOX)\n"}

HARMLESS = {
    "local-dict": (
        "def tally(items, modules=None):\n    modules = {}\n    for item in items:\n"
        "        modules[item] = 1\n    del modules[items[0]]\n    return modules\n"
    ),
}
WRITES = {
    "alias": "import sys\nmodules = sys.modules\nmodules[KEY] = 'planted'\n",
    "from-import": "from sys import modules\nmodules[KEY] = 'planted'\n",
    "from-import-alias": "from sys import modules as table\ntable[KEY] = 'planted'\n",
    "module-alias": "import sys as s\ns.modules[KEY] = 'planted'\n",
    "parameter": (
        "import sys\n\n\ndef put(modules):\n    modules[KEY] = 'planted'\n\n\nput(sys.modules)\n"
    ),
    "replaced-table": ("import sys\nsys.modules = {**sys.modules}\nsys.modules[KEY] = 'planted'\n"),
    "getattr": "import sys\ngetattr(sys, 'modules')[KEY] = 'planted'\n",
    "module-copy": "import sys\nthere = sys\nthere.modules[KEY] = 'planted'\n",
    "namespace-dict": (
        "import sys\nnamespace = sys.__dict__\nnamespace['modules'][KEY] = 'planted'\n"
    ),
    "star-import": "from sys import *\nmodules[KEY] = 'planted'\n",
    "import-module-alias": (
        "import importlib\nthere = importlib.import_module('sys')\nthere.modules[KEY] = 'planted'\n"
    ),
    "table-key-of-sys": (
        "import sys\nthere = sys.modules['sys']\nthere.modules[KEY] = 'planted'\n"
    ),
    "namespace-subscript": (
        "import sys\ntable = sys.__dict__['modules']\ntable[KEY] = 'planted'\n"
    ),
    "namespace-get": ("import sys\ntable = sys.__dict__.get('modules')\ntable[KEY] = 'planted'\n"),
    "namespace-computed-key": (
        "import sys\nname = 'mod' + 'ules'\ntable = sys.__dict__[name]\ntable[KEY] = 'planted'\n"
    ),
    "vars-subscript": "import sys\nvars(sys)['modules'][KEY] = 'planted'\n",
    "vars-get": ("import sys\ntable = vars(sys).get('modules')\ntable[KEY] = 'planted'\n"),
    "namespace-copy": (
        "import sys\ncopy = sys.__dict__.copy()\ncopy['modules'][KEY] = 'planted'\n"
    ),
    "sys-from-the-table": (
        "import sys\nthere = sys.modules['sys']\nthere.__dict__['modules'][KEY] = 'planted'\n"
    ),
    "sys-from-import-module": (
        "import importlib\nthere = importlib.import_module('sys')\n"
        "there.__dict__['modules'][KEY] = 'planted'\n"
    ),
    "untracked-alias": (
        "from os import sys as there\ntable = there.__dict__['modules']\ntable[KEY] = 'planted'\n"
    ),
    "untracked-computed-key": (
        "from os import sys as there\nname = 'mod' + 'ules'\n"
        "table = vars(there).get(name)\ntable[KEY] = 'planted'\n"
    ),
    "table-get-sys": (
        "from os import sys as there\nreceiver = there.modules.get('sys')\n"
        "table = getattr(receiver, 'modules')\ntable[KEY] = 'planted'\n"
    ),
    "table-pop-free-sys-name": (
        "import sys\nreceiver = sys.modules.get('sys')\ntable = getattr(receiver, 'modules')\n"
        "table[KEY] = 'planted'\n"
    ),
    "sys-by-attribute": (
        "import os\nreceiver = os.sys\ntable = getattr(receiver, 'modules')\n"
        "table[KEY] = 'planted'\n"
    ),
    "sys-bound-by-from-import": (
        "from os import sys as there\nreceiver = there\ntable = receiver.__dict__['modules']\n"
        "table[KEY] = 'planted'\n"
    ),
    "getattribute": (
        "from os import sys as there\ntable = there.__getattribute__('modules')\n"
        "table[KEY] = 'planted'\n"
    ),
    "attrgetter": (
        "import operator\nimport sys\ntable = operator.attrgetter('modules')(sys)\n"
        "table[KEY] = 'planted'\n"
    ),
    "call-receiver": (
        "import importlib\nimportlib.import_module('sys').modules[KEY] = 'planted'\n"
    ),
}


def tree(root: Path, extra: str) -> Path:
    rules: list[dict[str, Any]] = [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}]
    project(root, {**FILES, "src/app/service.py": SERVICE + extra}, contract_rules=rules)
    names = ("BOX", "Box")
    service = root / "src/app/service/.archkeel.json"
    provider = json.loads(service.read_text())
    operations = [{"name": name, "binding": f"app.service:{name}"} for name in names]
    provider["provides"] = [{"id": "api", "operations": operations}]
    service.write_text(json.dumps(provider))
    client = root / "src/app/client/.archkeel.json"
    consumer = json.loads(client.read_text())
    consumer["requires"][0]["through"] = [f"api.{name}" for name in names]
    client.write_text(json.dumps(consumer))
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    for step in (["add", "-A"], [*who, "commit", "-qm", "public"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    return root


def interface(binary: Path, root: Path) -> str:
    return verdict(binary, root)["frame"]["rules"]["INTERFACE"][1]


@pytest.mark.parametrize("name", sorted(HARMLESS))
def test_a_name_that_is_no_import_table_keeps_the_proof(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    assert interface(release_core, tree(tmp_path, "\n\n" + HARMLESS[name])) == "PASS"


@pytest.mark.parametrize("name", sorted(WRITES))
def test_a_write_to_the_real_table_opens_a_window(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    root = tree(tmp_path, f"\n\nKEY = {KEY!r}\n" + WRITES[name])
    frame = verdict(release_core, root)["frame"]
    expected = "UNKNOWN" if name == "star-import" else "PASS"
    assert frame["rules"]["INTERFACE"][1] == expected, frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        frame["locations"][id_]["path"] == "src/app/service/__init__.py"
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        for id_ in window["evidence"]
    )


@pytest.mark.parametrize("name", sorted(WRITES))
def test_the_withholding_plant_writes_the_real_table_under_cpython(name: str) -> None:
    source = f"KEY = {KEY!r}\n{WRITES[name]}\nimport sys\nprint(sys.modules.get(KEY))\n"
    done = subprocess.run(
        [sys.executable, "-c", source], capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, done.stderr
    assert done.stdout.strip() == "planted"
