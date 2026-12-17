# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A private (underscore) Python name is no port: a grant cannot reach it.

Evidence: docs/architecture/decisions/ad-09-components-declare-their-interface.md line 5
("Underscore names never qualify"), ad-2210 line 12, and native/eval/src/provider_door.rs
(`covers_port`: `name.starts_with('_')` gives no cover). The control is the same import of a
public name through a granted operation: it reads PASS. `N-fastapi-realworld` fails `REQUIRES` for
34 such crossings of private names.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from contract_projects import project, rule
from core_support import run

from archkeel.cli import core_only


def _requires(release_core: Path, tmp_path: Path, name: str) -> str:
    files = {
        "src/app/__init__.py": "",
        "src/app/lib/__init__.py": f"def {name}():\n    return 1\n",
        "src/app/cli/__init__.py": f"from app.lib import {name}\n",
    }
    provider = {
        "schema": "archkeel-contract-6",
        "id": "lib",
        "responsibilities": ["Hold the library."],
        "provides": [{"id": "api", "operations": [{"name": name, "binding": f"app.lib:{name}"}]}],
    }
    consumer = {
        "schema": "archkeel-contract-6",
        "id": "cli",
        "responsibilities": ["Call the library."],
        "requires": [{"component": "lib", "rationale": "Use it.", "through": [f"api.{name}"]}],
    }
    root = project(
        tmp_path,
        "python",
        files,
        rules=[rule("REQ", "complete_requires")],
        nodes={"src/app/lib": provider, "src/app/cli": consumer},
    )
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, envelope = run("validate", "--root", str(root))
    assert "frame" in envelope, json.dumps(envelope)[:300]
    return str(envelope["frame"]["rules"]["REQ"][1])


def test_a_public_name_reads_pass_and_the_same_private_name_reads_fail(
    release_core: Path, tmp_path: Path
) -> None:
    assert _requires(release_core, tmp_path / "public", "reach") == "PASS"
    assert _requires(release_core, tmp_path / "private", "_reach") == "FAIL"
