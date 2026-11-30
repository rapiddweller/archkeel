# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The written factory call can fail a rule. Its runtime effects stay open (AD-1780)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from core_support import run, runtime_status
from corpus_support import commit_tree
from test_collector_false_pass_sources import BASE

from archkeel.cli import core_only

FACTORY = """\
(function () {
  function first() { return 1; }
  function second() { return 2; }
  function make(other) { BRANCH return { run: first }; }
  window.Lib = { make };
})();
"""
FACTORY_WINDOW = "Factory call effects and returned members are not statically bounded"


@pytest.mark.parametrize(
    ("branch", "use", "permitted", "expected"),
    [
        pytest.param("", "made.run();", False, "FAIL", id="written-violation"),
        pytest.param("", "made.run();", True, "UNKNOWN", id="returned-member"),
        pytest.param(
            "if (other) return { run: second };",
            "made.run();",
            True,
            "UNKNOWN",
            id="branch",
        ),
        pytest.param("", "window.saved = made;", True, "UNKNOWN", id="escape"),
        pytest.param("", "", True, "UNKNOWN", id="unused-result"),
    ],
)
def test_factory_effects_stay_open(
    tmp_path: Path, release_core: Path, branch: str, use: str, permitted: bool, expected: str
) -> None:
    contract = json.loads(BASE["architecture-contract.json"])
    if permitted:
        contract["components"][0]["requires"] = [
            {"component": "b", "rationale": "The caller uses the factory."}
        ]
    files = {
        **BASE,
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.js": f"const made = window.Lib.make(false);\n{use}\n",
        "src/b/b.js": FACTORY.replace("BRANCH", branch),
    }
    for name, text in files.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    commit_tree(tmp_path)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, document = run("validate", "--root", str(tmp_path))

    frame = document["frame"]
    assert "REQUIRES" in frame["rules"], document
    assert runtime_status(frame, "REQUIRES") == expected
    windows = [
        window
        for windows in frame["windows"].values()
        for window in windows
        if window["cause"] == FACTORY_WINDOW
    ]
    assert len(windows) == 1, frame["collection_gaps"]
    assert any(
        frame["locations"][site]["path"] == "src/a/a.js" and frame["locations"][site]["line"] == 1
        for site in windows[0]["evidence"]
    )
