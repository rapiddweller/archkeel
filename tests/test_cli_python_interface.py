# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-504: `interface_boundary` on Python through the release core, against release 4.0.1.

Consumer: a CI job that reads the row of an `interface_boundary` rule of a Python project. Each
plant has the verdict of 4.0.1 (`Plant.four`) and the verdicts that the core may give. The core
gives the verdict of 4.0.1, or UNKNOWN where the survey cannot read a hop or the names of a module.
It never gives PASS where 4.0.1 gives FAIL or UNKNOWN, and never FAIL where 4.0.1 gives PASS.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from core_support import runtime_status
from python_interface_plants import Plant, build, plants
from test_cli_native_python_imports import verdict

PLANTS = plants()

WRITTEN_FAILURES = {
    "module public, name defined",
    "module public, no __all__",
    "reexport covered only at the second hop",
    "nested re-export: import in a function",
    "nested re-export: import in a class body",
    "nested re-export: aliased import in a function",
    "nested re-export: relative import in a function",
    "nested re-export: import in a lazy factory",
    "nested re-export: exact entry",
    "guarded import through a re-export",
    "guarded import of a private module",
}


@pytest.mark.parametrize("plant", PLANTS, ids=[plant.name for plant in PLANTS])
def test_the_core_gives_the_verdict_of_4_0_1_or_unknown_never_a_weaker_one(
    release_core: Path, tmp_path: Path, plant: Plant
) -> None:
    root = tmp_path / "p"
    root.mkdir()
    result = verdict(release_core, build(root, plant))
    frame = result["frame"]
    if plant.name in WRITTEN_FAILURES:
        assert frame["rules"]["BOUNDARY"][1] == "FAIL", frame
        assert frame["details"]["BOUNDARY"], frame
        return
    if plant.name.startswith("write from another module:"):
        expected = "PASS" if "all " in plant.name else "FAIL"
        assert frame["rules"]["BOUNDARY"][1] == expected, frame
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", frame
        assert any(
            frame["locations"][id_]["path"] == "src/app/lib/_patch.py"
            for window in frame["windows"]["WINDOWS-ACCEPTED"]
            for id_ in window["evidence"]
        )
        return
    if plant.name == "module with __getattr__, no __all__":
        assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN", frame
        assert "unread import binding" in frame["explained"]["BOUNDARY"]
        return
    core = runtime_status(result["frame"], "BOUNDARY")
    assert core in plant.core, (plant.name, core, result["frame"]["explained"])
    # The differential: PASS only where 4.0.1 passes, FAIL only where 4.0.1 or the truth fails.
    assert core != "PASS" or plant.four == "PASS", plant.name
    assert core != "FAIL" or plant.four == "FAIL" or plant.truth == "FAIL", plant.name
    if core != plant.four:
        assert core == "UNKNOWN" and plant.why or core == "FAIL" and plant.truth, plant.name
    # What Python binds at import time: a plant that fails in truth is never PASS, unless the
    # documents name it as an open false PASS and this test pins it.
    assert (core == "PASS" and plant.truth == "FAIL") == plant.open_pass, plant.name
