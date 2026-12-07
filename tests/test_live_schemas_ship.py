# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Every live schema exists in the checkout and in the folder that the wheel ships."""

import tomllib
from pathlib import Path

from archkeel.cli.core_schema import LIVE_SCHEMAS

ROOT = Path(__file__).resolve().parents[1]


def test_every_live_schema_exists_in_the_source_folder() -> None:
    assert len(set(LIVE_SCHEMAS)) == len(LIVE_SCHEMAS)
    missing = [name for name in LIVE_SCHEMAS if not (ROOT / "schema" / name).is_file()]
    assert missing == []


def test_the_wheel_ships_the_whole_schema_folder() -> None:
    project = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    forced = project["tool"]["hatch"]["build"]["targets"]["wheel"]["force-include"]
    assert forced["schema"] == "archkeel/schema"


def test_the_edit_outcomes_that_the_shell_reads_are_a_live_schema() -> None:
    from archkeel.cli.core_contract import OUTCOMES

    assert OUTCOMES, "the Shell reads the outcome table from the shipped file"
    assert "archkeel-edit-outcomes-1.json" in LIVE_SCHEMAS
