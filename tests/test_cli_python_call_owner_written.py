# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1780: a written call can violate ownership without resolving its implementation."""

import json
import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_native_python_imports import verdict
from test_cli_python_call_owner import STORE, call_owner_project

from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_frame import CoreCommand
from archkeel.cli.core_only import _exchange_scan

DIRECT = "from app.service import Store\n\ndef run():\n    return Store().page()\n"
TARGET = "app.service.Store.page"
WRITE = STORE.replace("        return", "        self.seen = True\n        return")
INIT = "    def __init__(self):\n        self.page = lambda: 'other'\n"


@pytest.mark.parametrize("patch_class", [False, True], ids=["receiver-write", "class-write"])
def test_written_member_call_fails_beside_an_open_inventory(
    release_core: Path, tmp_path: Path, patch_class: bool
) -> None:
    root = call_owner_project(tmp_path, STORE if patch_class else WRITE, DIRECT, TARGET)
    patch = root / "src/app/patch.py"
    if patch_class:
        patch.write_text(
            "from app.service import Store\n\nStore.page = lambda self: 'other'\n",
            encoding="utf-8",
        )
    setup = "import app.patch\n" if patch_class else ""
    result = "other" if patch_class else "store"
    subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            setup + f"from app.client import run; assert run() == {result!r}",
        ],
        cwd=root / "src",
        check=True,
    )
    project = ProjectRoot.of(root, None)
    frame = json.loads(
        _exchange_scan(
            Options(command=CoreCommand.REPORT, config=project.config, explorer=True),
            project,
            release_core,
            [],
        )[0]
    )
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "FAIL"], frame["explained"]
    [detail] = frame["details"]["OWN-PAGE"]
    assert detail["target"] == TARGET
    assert {"path": "src/app/client.py", "line": 4} in [
        frame["locations"][site] for site in detail["evidence"]
    ]
    [part] = frame["explorer"]
    [call] = [row for row in part["calls"] if row["expression"] == "Store().page"]
    assert call["status"] == "unresolved"

    contract = root / "architecture-contract.json"
    data = json.loads(contract.read_text())
    rule = next(rule for rule in data["rules"] if rule["id"] == "OWN-PAGE")
    rule["exact_sources"].append("app.client")
    contract.write_text(json.dumps(data))
    allowed = verdict(release_core, root, "report")["frame"]
    assert allowed["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]


def test_written_calls_do_not_complete_a_different_ownership_rule(
    release_core: Path, tmp_path: Path
) -> None:
    root = call_owner_project(tmp_path, WRITE, DIRECT, "app.other.Other.page", source="app.client")
    (root / "src/app/other.py").write_text(STORE.replace("Store", "Other"), encoding="utf-8")
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert "a selected call has no exact target" in frame["explained"]["OWN-PAGE"]


@pytest.mark.parametrize(
    ("provider", "caller", "result"),
    [
        pytest.param(WRITE + INIT, DIRECT, "other", id="own-initializer"),
        pytest.param(
            "class Base:\n" + INIT + WRITE.replace("Store:", "Store(Base):"),
            DIRECT,
            "other",
            id="inherited-initializer",
        ),
        pytest.param(
            WRITE + "    def __getattr__(self, name):\n        return lambda: 'other'\n",
            DIRECT,
            "store",
            id="getattr",
        ),
        pytest.param(
            WRITE + "    def __getattribute__(self, name):\n        return lambda: 'other'\n",
            DIRECT,
            "other",
            id="getattribute",
        ),
        pytest.param(
            "class Base:\n    def __getattribute__(self, name):\n        return lambda: 'other'\n"
            + WRITE.replace("Store:", "Store(Base):"),
            DIRECT,
            "other",
            id="base-hook",
        ),
        pytest.param(
            "class Meta(type):\n    pass\n" + WRITE.replace("Store:", "Store(metaclass=Meta):"),
            DIRECT,
            "store",
            id="metaclass",
        ),
        pytest.param(
            "def wrap(cls):\n    return cls\n\n@wrap\n" + WRITE,
            DIRECT,
            "store",
            id="decorated",
        ),
        pytest.param(
            "class Other:\n    def page(self):\n        return 'other'\n"
            + WRITE
            + "    def __new__(cls):\n        return Other()\n",
            DIRECT,
            "other",
            id="new-returns-another-class",
        ),
        pytest.param(
            WRITE,
            DIRECT.replace("def run():", "def run():\n    Store = Other")
            + "\nclass Other:\n    def page(self): return 'other'\n",
            "other",
            id="rebound-class",
        ),
        pytest.param(
            WRITE,
            DIRECT.replace("Store().page()", "(lambda: Store())().page()"),
            "store",
            id="computed-receiver",
        ),
    ],
)
def test_open_receiver_does_not_give_a_written_member_violation(
    release_core: Path, tmp_path: Path, provider: str, caller: str, result: str
) -> None:
    root = call_owner_project(tmp_path, provider, caller, TARGET)
    subprocess.run(
        [sys.executable, "-B", "-c", f"from app.client import run; assert run() == {result!r}"],
        cwd=root / "src",
        check=True,
    )
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["OWN-PAGE"] == ["call_owner", "UNKNOWN"]
    assert not frame["violations"].get("OWN-PAGE")
