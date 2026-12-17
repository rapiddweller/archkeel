# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-668: a star import may take the item that a `target_symbol` rule forbids, so it never passes.

`pkg.base.vocab` defines `Profile`; the rule forbids `pkg.app` to name it. python3.12 runs each
plant and shows that `pkg.app` holds the member. A direct import and a re-export under another
name give FAIL; a star import gives UNKNOWN, because the scan does not list the names it takes.
"""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from contract_projects import project, rule
from core_support import run

from archkeel.cli import core_only

pytestmark = pytest.mark.skipif(
    shutil.which("python3.12") is None, reason="python3.12 is the oracle"
)

VOCAB = "import enum\n\n\nclass Profile(enum.Enum):\n    DART = 1\n\n\ndef other():\n    return 1\n"
PLANTS = [
    ("direct", "from pkg.base.vocab import Profile\n\nX = Profile.DART\n", "FAIL"),
    ("re-export under another name", "from pkg.base import Lang\n\nX = Lang.DART\n", "FAIL"),
    ("star import", "from pkg.base.vocab import *\n\nX = Profile.DART\n", "UNKNOWN"),
    ("no use of the item", "from pkg.base.vocab import other\n\nX = other()\n", "PASS"),
]


def _write(root: Path, app: str) -> None:
    files = {
        "pkg/__init__.py": "",
        "pkg/base/__init__.py": "from .vocab import Profile as Lang\n",
        "pkg/base/vocab.py": VOCAB,
        "pkg/app/__init__.py": app,
    }
    forbidden = rule(
        "NO-PROFILE",
        "forbidden_dependency",
        source="pkg.app",
        target="pkg.base",
        target_symbol="Profile",
        include_type_checking=True,
    )
    scan = 'language = "python"\nroots = ["pkg"]\nnamespace = "pkg"\npython = "3.12"\n'
    project(root, "python", files, rules=[forbidden], scan=scan)


@pytest.mark.parametrize(("name", "app", "status"), PLANTS, ids=[p[0] for p in PLANTS])
def test_a_star_import_never_passes_a_symbol_rule(
    core_binary: Path, tmp_path: Path, name: str, app: str, status: str
) -> None:
    _write(tmp_path, app)
    truth = subprocess.run(
        [
            "python3.12",
            "-I",
            "-c",
            "import sys; sys.path.insert(0, '.'); import pkg.app as a; print(a.X)",
        ],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        check=True,
    )
    assert truth.stdout.strip() in {"Profile.DART", "1"}, truth
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: core_binary)
        _, result = run("validate", "--root", str(tmp_path))
    rules = result["frame"]["rules"]
    assert rules["NO-PROFILE"][1] == status, (name, result["frame"].get("details"))
