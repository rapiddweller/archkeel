# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1062: the PR gate fetches the pinned real projects only when a change can alter their result.

Consumer: a PR author whose collector change turns a real project from PASS into UNKNOWN. The
fixture matrix pins that result, but the two network fixtures need the fetch. Only the paths below
turn the fetch on, and the area job of the CLI tests is the only one that receives it.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tools import select_areas
from tools.areas import fetch_sources

ROOT = Path(__file__).parents[1]


def test_a_change_that_can_alter_a_real_project_fetches_its_source() -> None:
    for path in (
        "src/engine/collection/collectors/python/src/survey/hazards_comprehension.rs",
        "src/engine/collection/collectors/dart/src/lib.rs",
        "tools/rustc-facts/src/main.rs",
        "fixtures/matrix.json",
        "fixtures/N-fastapi-realworld/SOURCE.json",
        "tools/fixture_source.py",
        ".github/workflows/_tests.yml",
    ):
        assert fetch_sources([path]), path


def test_other_changes_stay_offline() -> None:
    for path in ("docs/known-limits.md", "src/archkeel/cli/main.py", "tools/areas.py", "README.md"):
        assert not fetch_sources([path]), path
    assert not fetch_sources([])


def test_the_selector_prints_the_decision(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    for paths, expected in ((["src/engine/core/src/main.rs"], "fetch"), (["docs/a.md"], "skip")):
        monkeypatch.setattr(select_areas, "changed", lambda base, paths=paths: paths)
        assert select_areas.main(["--fetch", "base"]) == 0
        assert capsys.readouterr().out == f"{expected}\n"


def test_the_selector_exits_non_zero_on_a_bad_ref() -> None:
    done = subprocess.run(
        ["python3", "-m", "tools.select_areas", "--fetch", "no-such-ref"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode != 0 and done.stdout == ""
