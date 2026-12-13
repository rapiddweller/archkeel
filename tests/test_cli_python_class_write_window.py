# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A foreign class write is a window, not a dependency of the caller."""

import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_native_python_imports import RULE, project, verdict

STORE = "class Store:\n    def page(self): return 'store'\n"
IMPORTED = "from app.service import Store\ndef run(): return Store().page()\n"


@pytest.mark.parametrize("replacement", ["secret", "choose()"])
def test_class_write_has_a_window_at_its_site(
    release_core: Path, tmp_path: Path, replacement: str
) -> None:
    root = project(
        tmp_path,
        {"src/app/__init__.py": "", "src/app/service.py": STORE, "src/app/client.py": IMPORTED},
        contract_rules=[
            {
                **RULE,
                "id": "FORBID",
                "kind": "forbidden_dependency",
                "source": "app.client",
                "target": "app.secret",
                "include_type_checking": True,
            }
        ],
    )
    (root / "src/app/secret.py").write_text("def secret(self): return 'secret'\n")
    (root / "src/app/patch.py").write_text(
        "from app.service import Store\n"
        "from app.secret import secret\n"
        "def choose(): return secret\n"
        f"Store.page = {replacement}\n"
    )
    subprocess.run(
        [
            sys.executable,
            "-c",
            "import app.patch; from app.client import run; assert run() == 'secret'",
        ],
        cwd=root / "src",
        check=True,
    )
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["FORBID"][1] == "PASS"
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        gap["reason"] == "escaped_write: module namespace can change"
        and any(
            frame["locations"][site]["path"] == "src/app/patch.py"
            and frame["locations"][site]["line"] == 4
            for site in gap["evidence"]
        )
        for gap in frame["collection_gaps"]
    )


@pytest.mark.parametrize(
    "patch",
    [
        "class Local:\n    def patch(self):\n        self.page = lambda self: 'secret'\n"
        "Local.patch(Store)\n",
        "class Local:\n    def __new__(cls): return Store\n"
        "receiver = Local()\nreceiver.page = lambda self: 'secret'\n",
        "class Local: pass\nfor Local in [Store]: pass\nLocal.page = lambda self: 'secret'\n",
        "class Local: pass\n(Local := Store)\nLocal.page = lambda self: 'secret'\n",
        "def redirect(cls): return Store\n@redirect\nclass Local: pass\n"
        "Local.page = lambda self: 'secret'\n",
        "class Meta(type):\n    def __new__(cls, n, b, ns): return Store\n"
        "class Local(metaclass=Meta): pass\nLocal.page = lambda self: 'secret'\n",
        "class Meta(type):\n    def __new__(cls, n, b, ns): return Store if n == 'Local' "
        "else super().__new__(cls, n, b, ns)\n"
        "class Base(metaclass=Meta): pass\nclass Local(Base): pass\n"
        "Local.page = lambda self: 'secret'\n",
    ],
    ids=[
        "method-parameter",
        "constructor-returns-class",
        "loop",
        "walrus",
        "decorator",
        "metaclass",
        "inherited-metaclass",
    ],
)
def test_unbounded_receivers_have_a_window(release_core: Path, tmp_path: Path, patch: str) -> None:
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/service.py": STORE,
            "src/app/client.py": IMPORTED,
            "src/app/patch.py": "from app.service import Store\n" + patch,
        },
        contract_rules=[],
    )
    subprocess.run(
        [
            sys.executable,
            "-c",
            "import app.patch; from app.client import run; assert run() == 'secret'",
        ],
        cwd=root / "src",
        check=True,
    )
    # The helper writes a component file `x.py` as `x/__init__.py`; the site path names that file.
    written = "src/app/patch/__init__.py"
    assert (root / written).is_file()
    frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    # `Local.patch(Store)` writes `self.page` of a class that the module reads other than as a
    # construction: the write is no own state (a known conservative window), not a namespace write.
    reason = (
        "escaped_write: own-state not proven: the class is read other than as a construction "
        "or an annotation"
        if patch.startswith("class Local:\n    def patch(self):")
        else "escaped_write: module namespace can change"
    )
    assert any(
        gap["reason"] == reason
        and any(frame["locations"][site]["path"] == written for site in gap["evidence"])
        for gap in frame["collection_gaps"]
    )
