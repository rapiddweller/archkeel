# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A marker-6 contract through the product entry: a refusal is never a PASS to a consumer."""

from __future__ import annotations

import contextlib
import io
import json
import shutil
import subprocess
from pathlib import Path

import pytest

from archkeel.cli import core_only

ROOT = Path(__file__).resolve().parents[1]
LOCAL = "shop.src.data.local_x2e_ts"
PAGE = "shop.src.presentation.page_x2e_ts"


def _node(identifier: str, **fields: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own its directory."],
        **fields,
    }


def _repository(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    shutil.copytree(ROOT / "fixtures" / "H-typescript", repo)
    (repo / "architecture-contract.json").unlink()
    (repo / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "shop"\n'
        'contract = ".archkeel.json"\ntsconfig = "tsconfig.json"\n',
        encoding="utf-8",
    )
    # A symbol-level grant: TypeScript is supported at import level, so the run must be refused.
    root = _node(
        "app",
        requires=[{"component": "data", "rationale": "Use it.", "through": ["ports.run"]}],
        rules=[
            {
                "id": "REQ",
                "kind": "complete_requires",
                "rationale": "Use only where granted.",
                "provenance": ["docs/architecture/shop.md"],
                "decided_by": "architect",
            }
        ],
    )
    data = _node(
        "data",
        provides=[{"id": "ports", "operations": [{"name": "run", "binding": f"{LOCAL}:local"}]}],
    )
    for path, node in ((".archkeel.json", root), ("src/data/.archkeel.json", data)):
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(node), encoding="utf-8")
    for command in (
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "v6"],
    ):
        subprocess.run(["git", *command], cwd=repo, check=True)
    return repo


def test_a_refused_marker_6_run_is_not_a_pass_for_the_exit_code_or_the_frame(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = core_only.run(["validate", "--root", str(_repository(tmp_path)), "--json"])
    frame = json.loads(output.getvalue())
    assert code == 2, frame
    # AD-735: a refusal has no verdict, so its status is null (the key stays in the envelope).
    assert frame.get("outcome") == "command_refused" and frame["status"] is None, frame
    assert "symbol-level through port" in json.dumps(frame), frame
