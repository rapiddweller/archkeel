# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A type alias that names itself leaves the Python code index usable and has a limit (AD-4408)."""

from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.git.repository import prepare_disposable_git

SOURCE = """from typing import Dict, List, Union
class Box: pass
def use():
    Items = Dict[str, "Json"]
    Rows = List["Json"]
    Json = Union[Items, Rows]
    return Box(Json)
"""


def test_the_caller_answer_names_the_alias_without_a_known_type(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    (root / "app").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="python"\nroots=["app"]\nnamespace="app"\n'
    )
    (root / "app/__init__.py").write_text("")
    (root / "app/api.py").write_text(SOURCE)
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("Box", answer="complete")
        (box,) = [row for row in found["items"] if row["name"].endswith(".Box")]
        answer = api.call_paths(box["id"], found["snapshot"], direction="in")
    assert [step["locations"][0]["line"] for row in answer["items"] for step in row["calls"]] == [7]
    reasons = [item["reason"] for item in answer["coverage"]["call_coverage_limitations"]]
    assert [reason.split(": ")[0] for reason in reasons] == ["app/api.py:4", "app/api.py:5"]
