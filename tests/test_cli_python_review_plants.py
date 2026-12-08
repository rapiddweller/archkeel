# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-504: the plants of the delta review of #1178, through the release core.

Consumer: a CI job that reads the row of an `interface_boundary` rule on Python. The plants write
to a package from another module, bind a package name by a statement that is no plain top-level
one, or open a package with `__getattr__`. Python binds something other than the public thing, so
the row must not be PASS. The plants of `OPEN` are named open false PASS and pinned as PASS.
These plants fail against `05a34180b`, the head that the review attacked.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from python_interface_plants import GRAPH, Plant, write_contract
from python_review_plants import OPEN
from python_review_plants import PLANTS as WRITES
from python_review_shadows import PLANTS as SHADOWS
from test_cli_native_python_imports import rows, verdict


def build(root: Path, plant: dict[str, Any]) -> Path:
    files = {
        "src/app/__init__.py": "",
        "src/app/consumer.py": plant["consumer"],
        "docs/target.md": GRAPH,
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
        "archkeel.toml": ('[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'),
    }
    for key, text in plant["files"].items():
        place = key if key.startswith(("src/", "ROOT/")) else "src/app/lib/" + key
        files[place.removeprefix("ROOT/")] = text
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    write_contract(root, Plant("review", plant["consumer"], tuple(plant["public"])))
    from corpus_support import commit_tree

    commit_tree(root)
    return root


PLANTS = {**WRITES, **SHADOWS}


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_no_plant_gives_a_pass_that_python_does_not_back(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    plant = PLANTS[name]
    root = tmp_path / "p"
    root.mkdir()
    result = verdict(release_core, build(root, plant))
    row = rows(result)["BOUNDARY"]
    if name in {"a-control-clean", "a-method-default-walrus", "d-S1-tc-chain"}:
        assert row == "FAIL", (name, row)
        assert any(item["target"] == "app.lib:f" for item in result["frame"]["details"]["BOUNDARY"])
        return
    if name.startswith("b-all-") or name == "x-target-module-write":
        # AD-2260: the door rule reads PASS; the write is a window, its own FAIL, and the run fails.
        frame = result["frame"]
        assert row == "PASS", (name, row)
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", (name, frame)
        assert (result["status"], result["exit_code"]) == ("FAIL", 1), (name, result["status"])
        assert any(
            frame["locations"][id_]["path"] == "src/app/lib/_patch.py"
            for window in frame["windows"]["WINDOWS-ACCEPTED"]
            for id_ in window["evidence"]
        )
        return
    if name in OPEN:
        assert row == "PASS", (name, row)
    elif plant["truth"] == "FAIL":
        assert row != "PASS", (name, row)
    else:
        assert row != "FAIL", (name, row)
