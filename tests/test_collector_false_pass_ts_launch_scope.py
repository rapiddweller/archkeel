# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""A declared Node launch retains active preloads and does not narrow the TS source scope."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest
from test_collector_false_pass_ts_preload import _node, _validate

ENTRY = "tools/compile.cjs"
MANIFEST = "tools/package.json"
SCOPE = "archkeel-node-launch.json"
PRELOAD = "../fixtures/preload.cjs"


def _scope(files: dict[str, str], *names: str) -> str:
    inputs = {name: hashlib.sha256(files[name].encode()).hexdigest() for name in names}
    return json.dumps({"entry": ENTRY, "inputs": inputs})


@pytest.mark.parametrize("case", ["unscoped", "bound", "stale", "external", "omitted", "unowned"])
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
    if case != "unscoped":
        files[SCOPE] = quiet_scope if case == "stale" else _scope(files, ENTRY, MANIFEST)
    if case == "omitted":
        files[SCOPE] = _scope(files, MANIFEST)
    if case == "unowned":
        files["src/missing-owner.ts"] = "export const missed = 1;\n"

    frame = _validate(tmp_path, release_core, files)["frame"]
    args = ("--require", PRELOAD) if active else ()
    result = _node(tmp_path / "repo/tools", *args, "compile.cjs")
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == ("2" if active else "1")
    if case == "unowned":
        assert frame["rules"]["ASSIGNMENT"][1] == "FAIL"
    else:
        expected = "PASS" if case == "bound" else "UNKNOWN"
        assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    reasons = [gap["reason"] for gap in frame["collection_gaps"]]
    if case == "stale":
        assert any("changed or unread input: tools/package.json" in reason for reason in reasons)
    elif case == "external":
        assert any(
            "patches the module loader at fixtures/preload.cjs" in reason for reason in reasons
        )
    elif case == "omitted":
        assert any("does not bind its entry" in reason for reason in reasons)
