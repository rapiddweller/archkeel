# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The wire spellings of the graph protocol script stay byte-equal to the recorded ones.

`report-graph-protocol.js` is the source of every enum spelling that the Explorer page reads. The
test runs the script in Node with a stub page, dumps both namespaces (each enum member and the
name of each function) and compares them with the recorded copy. Not claimed: the behaviour of the
functions; only their names and the enum values are pinned.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).parents[1]
SCRIPT = ROOT / "native/report/assets/explorer/report-graph-protocol.js"
GOLDEN = ROOT / "tests/golden/report/graph_protocol_spellings.json"
DUMP = """
import { readFileSync } from "node:fs";
import vm from "node:vm";
const words = { PASS: "pass", FAIL: "fail", UNKNOWN: "unknown" };
const page = { getElementById: () => ({ textContent: JSON.stringify({ status_words: words }) }) };
const context = { document: page };
vm.createContext(context);
const publish = ";this.G=ArchkeelGraphProtocol;this.S=ArchkeelGraphSceneProtocol";
vm.runInContext(readFileSync(process.argv[1], "utf8") + publish, context);
const dump = {};
for (const name of ["G", "S"]) {
  dump[name] = {};
  for (const key of Object.keys(context[name]).sort()) {
    const value = context[name][key];
    dump[name][key] = typeof value === "function" ? "function" : JSON.parse(JSON.stringify(value));
  }
}
console.log(JSON.stringify(dump, null, 1));
"""


def _dump(script: Path) -> dict[str, dict[str, object]]:
    node = shutil.which("node")
    if node is None:
        pytest.skip("node is the runtime of the page script")
    done = subprocess.run(
        [node, "--input-type=module", "-e", DUMP, str(script)],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(done.stdout)


def test_the_enum_spellings_and_function_names_equal_the_recorded_ones() -> None:
    assert _dump(SCRIPT) == json.loads(GOLDEN.read_text(encoding="utf-8"))


def test_a_changed_spelling_is_detected(tmp_path: Path) -> None:
    changed = tmp_path / "changed.js"
    changed.write_text(
        SCRIPT.read_text(encoding="utf-8").replace('CALLS: "calls"', 'CALLS: "call"'),
        encoding="utf-8",
    )
    assert _dump(changed) != json.loads(GOLDEN.read_text(encoding="utf-8"))
