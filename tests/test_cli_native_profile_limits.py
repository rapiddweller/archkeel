# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Profile statements release no actual source gap and make no PASS proof."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest
from core_support import SUFFIX
from corpus_support import case as corpus_case
from corpus_support import commit_tree, materialized

pytestmark = pytest.mark.usefixtures("typescript_compiler")

MAIN = "shop.src.main_x2e_ts"
PRIVATE = "missing provider publication"


def scan(built: Path, root: Path) -> dict[str, Any]:
    request = {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(root.resolve()),
        "config": "archkeel.toml",
    }
    done = subprocess.run(
        [str(built / f"archkeel-core{SUFFIX}"), "scan"],
        input=json.dumps(request),
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    assert done.returncode in (0, 3), done.stderr
    frame: dict[str, Any] = json.loads(done.stdout)["frame"]
    assert frame["outcome"] == "completed", frame
    frame["rules"] = {key: value[1] for key, value in frame["rules"].items()}
    return frame


@pytest.mark.parametrize("fixture_dirty", [False, True])
@pytest.mark.parametrize("checkout_dirty", [False, True])
def test_scan_derives_fixture_state_not_the_callers_checkout(
    built: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    fixture_dirty: bool,
    checkout_dirty: bool,
) -> None:
    checkout = tmp_path / "checkout"
    checkout.mkdir()
    (checkout / "tracked").write_text("base")
    commit_tree(checkout)
    if checkout_dirty:
        (checkout / "untracked").write_text("build output")
    monkeypatch.chdir(checkout)
    with materialized(corpus_case("fixture/H-typescript")) as root:
        contract_path = root / ".archkeel.json"
        contract = json.loads(contract_path.read_text())
        contract.pop("declarations", None)
        contract_path.write_text(json.dumps(contract))
        (root / "tracked-state.txt").write_text("committed fixture")
        commit_tree(root)
        if fixture_dirty:
            (root / "untracked").write_text("fixture change")
        frame = scan(built, root)
        snapshot = frame["self_test"]["collect"]["request"]["snapshot"]
        assert snapshot["root"] == str(root.resolve())
        assert snapshot["dirty"] is fixture_dirty


def test_a_module_public_interface_releases_no_actual_gap(built: Path) -> None:
    case = corpus_case("fixture/H-typescript")
    with materialized(case) as root:
        path = root / ".archkeel.json"
        contract = json.loads(path.read_text())
        # The data node publishes `local.ts` in `src/data/.archkeel.json`: its module interface.
        data = json.loads((root / "src/data/.archkeel.json").read_text())
        assert data["modules"] == ["shop.src.data.local_x2e_ts"]
        # AD-466: `complete_requires` decides each pair; without it 4.0.1 names open decisions.
        kept = {"DOMAIN-NO-DATA", "REQUIRES"}
        contract["rules"] = [r for r in contract["rules"] if r["id"] in kept]
        path.write_text(json.dumps(contract))
        before = scan(built, root)
        assert before["rules"] == {
            "DOMAIN-NO-DATA": "PASS",
            "REQUIRES": "PASS",
            "FIXED-RUNTIME-LOAD": "PASS",
            "WINDOWS-ACCEPTED": "PASS",
        }, before
        assert before["status"] == "PASS", before
        source = root / "src/domain/order.ts"
        source.write_text(source.read_text() + '\nimport(globalThis["forbiddenModule"]);\n')
        planted = scan(built, root)
    assert planted["rules"]["WINDOWS-ACCEPTED"] == "FAIL", planted
    assert planted["status"] == "FAIL", planted
