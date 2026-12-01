# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""A declared Node launch retains active preloads and does not narrow the TS source scope."""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from test_collector_false_pass_sources import BASE
from test_collector_false_pass_ts_preload import _node, _validate

ENTRY = "tools/compile.cjs"
MANIFEST = "tools/package.json"
CONTRACT = "architecture-contract.json"
PRELOAD = "../fixtures/preload.cjs"


def _scope(files: dict[str, str], *names: str, entry: str = ENTRY, approved: bool = True) -> str:
    inputs = {name: hashlib.sha256(files[name].encode()).hexdigest() for name in names}
    pattern = {
        "id": "NODE-LAUNCH",
        "premise_id": "P-NODE-LAUNCH",
        "window_kind": "typescript_node_launch",
        "node_launch": {"entry": entry, "inputs": inputs},
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "This build starts the written Node launch.",
    }
    digest = hashlib.sha256(json.dumps(pattern, sort_keys=True, separators=(",", ":")).encode())
    pattern["entry_digest"] = digest.hexdigest() if approved else "0" * 64
    contract = json.loads(BASE[CONTRACT])
    contract["schema_version"] = "3.25.0"
    contract["declarations"] = {"window_patterns": [pattern]}
    return json.dumps(contract)


@pytest.mark.parametrize(
    "case", ["unscoped", "bound", "unsigned", "stale", "external", "omitted", "unowned"]
)
def test_the_scope_preserves_the_written_launch_and_source_checks(
    tmp_path: Path, release_core: Path, case: str
) -> None:
    files = {
        ENTRY: "console.log(require('./value.cjs'));\n",
        MANIFEST: '{"scripts":{"build":"node compile.cjs"}}',
        "tools/value.cjs": "module.exports = 1;\n",
        "fixtures/package.json": '{"scripts":{"start":"nest start"}}',
        "fixtures/preload.cjs": (
            "require.cache[require.resolve('../tools/value.cjs')] = {exports: 2};\n"
        ),
    }
    quiet_scope = _scope(files, ENTRY, MANIFEST)
    active = case in {"stale", "external"}
    if active:
        files[MANIFEST] = json.dumps(
            {"scripts": {"build": f"node --require {PRELOAD} compile.cjs"}}
        )
    if case == "stale":
        files[CONTRACT] = quiet_scope
    elif case != "unscoped":
        inputs = (MANIFEST,) if case == "omitted" else (ENTRY, MANIFEST)
        files[CONTRACT] = _scope(files, *inputs, approved=case != "unsigned")
    if case == "unowned":
        files["src/missing-owner.ts"] = "export const missed = 1;\n"

    frame = _validate(tmp_path, release_core, files)["frame"]
    args = ("--require", PRELOAD) if active else ()
    result = _node(tmp_path / "repo/tools", *args, "compile.cjs")
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == ("2" if active else "1")
    if case == "omitted":
        assert not frame["rules"], frame
        return
    if case == "unowned":
        assert frame["rules"]["ASSIGNMENT"][1] == "FAIL"
    else:
        expected = "PASS" if case == "bound" else "UNKNOWN"
        assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    reasons = [gap["reason"] for gap in frame["collection_gaps"]]
    if case == "bound":
        [premise] = frame["premises"]["REQUIRES"]
        assert premise["kind"] == "approved_launch"
        assert premise["subject"] == "P-NODE-LAUNCH"
        assert premise["approval"]["approved_by"] == "fixture reviewer"
    elif case == "stale":
        assert any("changed or unread input: tools/package.json" in reason for reason in reasons)
    elif case == "external":
        assert any(
            "patches the module loader at fixtures/preload.cjs" in reason for reason in reasons
        )
    elif case == "unsigned":
        assert "launch approval or its inputs are stale" in frame["explained"]["REQUIRES"]


def test_an_added_npmrc_expires_the_approved_launch(tmp_path: Path, release_core: Path) -> None:
    npm = shutil.which("npm")
    if npm is None:
        pytest.skip("npm is required to verify the package script")
    files = {
        ENTRY: "console.log('compiler ran');\n",
        MANIFEST: '{"scripts":{"build":"node compile.cjs"}}',
        "fixtures/preload.cjs": "console.log('preload ran');\n",
    }
    files[CONTRACT] = _scope(files, ENTRY, MANIFEST)
    before = _validate(tmp_path / "before", release_core, files)["frame"]
    assert before["rules"]["REQUIRES"][1] == "PASS", before["explained"]
    files["tools/.npmrc"] = f"node-options=--require {PRELOAD}\n"
    frame = _validate(tmp_path, release_core, files)["frame"]
    ran = subprocess.run(
        [npm, "run", "--silent", "build"],
        cwd=tmp_path / "repo/tools",
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert ran.stdout.splitlines() == ["preload ran", "compiler ran"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["explained"]
    assert any(
        "Node launch has an unreviewed preload configuration: tools/.npmrc" in gap["reason"]
        for gap in frame["collection_gaps"]
    )


def test_an_unsigned_opaque_launcher_keeps_the_scope_open(
    tmp_path: Path, release_core: Path
) -> None:
    entry = "tools/compile.py"
    files = {
        entry: f"import subprocess\nsubprocess.run(['node', '--require', {PRELOAD!r}, "
        "'compile.cjs'], check=True)\n",
        ENTRY: "console.log('compiler ran');\n",
        "fixtures/preload.cjs": "console.log('preload ran');\n",
        "fixtures/package.json": '{"scripts":{"start":"nest start"}}',
    }
    files[CONTRACT] = _scope(files, entry, ENTRY, entry=entry, approved=False)
    frame = _validate(tmp_path, release_core, files)["frame"]
    ran = subprocess.run(
        [sys.executable, "compile.py"],
        cwd=tmp_path / "repo/tools",
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert ran.stdout.splitlines() == ["preload ran", "compiler ran"]
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert "launch approval or its inputs are stale" in frame["explained"]["REQUIRES"]
