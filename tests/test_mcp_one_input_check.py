# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each query checks the project inputs once, and no check serves a second query (AD-4463)."""

import json
from collections.abc import Callable, Iterator
from concurrent.futures import wait
from contextlib import ExitStack
from datetime import UTC, datetime
from pathlib import Path

import pytest
from mcp_support import python_project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code import impact
from archkeel.explorer.code.operations import _CodeTools, open_code_tools
from archkeel.explorer.publish import current_store

_CHANGED_INDEX = "sources changed while publishing the code index"


@pytest.fixture
def root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    path = tmp_path / "repo"
    python_project(path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    return path


@pytest.fixture
def api(root: Path, release_core: Path) -> Iterator[_CodeTools]:
    with ExitStack() as lease:
        yield open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)


@pytest.fixture
def commands(monkeypatch: pytest.MonkeyPatch) -> list[str]:
    """The core commands in the order of their start."""
    seen: list[str] = []
    real = current_store.exchange

    def spy(binary: str, kind: str, request: bytes, *args: object, **kwargs: object):
        seen.append(kind)
        return real(binary, kind, request, *args, **kwargs)

    monkeypatch.setattr(current_store, "exchange", spy)
    return seen


def add(root: Path, name: str) -> None:
    (root / "src/app/extra.py").write_text(f"def {name}():\n    return 2\n")


def names(answer: dict[str, object]) -> list[str]:
    items = answer["items"]
    assert isinstance(items, list)
    return [item["name"].rpartition(".")[2] for item in items]


@pytest.mark.parametrize("answer", ["first", "complete"])
def test_a_definition_written_between_two_queries_is_found(
    root: Path, api: _CodeTools, answer: str
) -> None:
    assert api.code_search("calculate", answer="complete")["index_state"] == "complete"
    assert names(api.code_search("brand_new", answer=answer)) == []
    add(root, "brand_new")
    assert names(api.code_search("brand_new", answer=answer)) == ["brand_new"]


def test_a_removed_and_a_moved_definition_do_not_stay(root: Path, api: _CodeTools) -> None:
    add(root, "brand_new")
    assert names(api.code_search("brand_new", answer="complete")) == ["brand_new"]
    extra = root / "src/app/extra.py"
    extra.rename(root / "src/app/moved.py")
    (moved,) = api.code_search("brand_new", answer="complete")["items"]
    assert moved["path"] == "src/app/moved.py"
    (root / "src/app/moved.py").unlink()
    gone = api.code_search("brand_new")
    assert gone["items"] == [] and gone["index_state"] == "complete"


def test_an_edit_and_its_undo_give_the_first_index_again(root: Path, api: _CodeTools) -> None:
    before = api.code_search("calculate", answer="complete")["snapshot"]
    add(root, "brand_new")
    assert api.code_search("calculate", answer="complete")["snapshot"] != before
    (root / "src/app/extra.py").unlink()
    assert api.code_search("calculate", answer="complete")["snapshot"] == before
    assert api.index_state()["state"] == "complete"


def test_an_old_snapshot_is_refused_after_an_edit(root: Path, api: _CodeTools) -> None:
    found = api.code_search("calculate", answer="complete")
    (item, *_) = found["items"]
    add(root, "brand_new")
    with pytest.raises(ValueError, match="code snapshot changed"):
        api.call_paths(item["id"], found["snapshot"])
    with pytest.raises(ValueError, match="code snapshot changed"):
        api.code_source(found["snapshot"], item["reference"])


def test_each_warm_query_runs_one_check(api: _CodeTools, commands: list[str]) -> None:
    found = api.code_search("calculate", answer="complete")
    (item, *_) = found["items"]
    queries: tuple[Callable[[], object], ...] = (
        lambda: api.code_search("calculate"),
        lambda: api.code_search("calculate", answer="complete"),
        lambda: api.code_search("calculate", scope="calls"),
        lambda: api.code_search("absent"),
        lambda: api.code_source(found["snapshot"], item["reference"]),
        lambda: api.call_paths(item["id"], found["snapshot"]),
        lambda: api.check_index_coverage(paths=["src/app/logic.py"]),
        lambda: api.search_code("calculate"),
        lambda: api.query_graph("MATCH (n) RETURN n LIMIT 1"),
        lambda: api.index_state(),
    )
    for number, ask in enumerate(queries):
        commands.clear()
        ask()
        assert commands == ["check-identity"], number
        ask()
        assert commands == ["check-identity"] * 2, number


def test_a_new_connection_on_a_warm_store_runs_one_check(
    root: Path, release_core: Path, api: _CodeTools, commands: list[str]
) -> None:
    api.code_search("calculate", answer="complete")
    commands.clear()
    with ExitStack() as lease:
        second = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert second.code_search("calculate")["index_state"] == "complete"
        assert commands == ["check-identity"]


def test_a_cold_query_and_its_background_build_share_one_check(
    api: _CodeTools, commands: list[str]
) -> None:
    early = api.code_search("calculate")
    assert early["index_state"] == "building"
    build = api.index.first._build
    assert build is not None
    wait([build.result])
    assert commands == ["check-identity", "scan", "scan"]
    assert early["freshness_checked_at"]


def edit_before_the_code_scan(monkeypatch: pytest.MonkeyPatch, edit: Callable[[], None]) -> None:
    real = current_store.exchange

    def spy(binary: str, kind: str, request: bytes, *args: object, **kwargs: object):
        if kind == "scan" and json.loads(request)["code_index"]:
            edit()
        return real(binary, kind, request, *args, **kwargs)

    monkeypatch.setattr(current_store, "exchange", spy)


def test_an_edit_during_a_build_is_refused_and_the_next_query_sees_it(
    root: Path, api: _CodeTools, monkeypatch: pytest.MonkeyPatch
) -> None:
    with monkeypatch.context() as patch:
        edit_before_the_code_scan(patch, lambda: add(root, "brand_new"))
        with pytest.raises(current_store.CoreError, match=_CHANGED_INDEX):
            api.code_search("brand_new", answer="complete")
    assert names(api.code_search("brand_new", answer="complete")) == ["brand_new"]


def test_a_contract_edit_during_a_build_is_refused(
    root: Path, api: _CodeTools, monkeypatch: pytest.MonkeyPatch
) -> None:
    config = root / "archkeel.toml"
    changed = config.read_text() + "\n# another configuration\n"
    edit_before_the_code_scan(monkeypatch, lambda: config.write_text(changed) and None)
    with pytest.raises(current_store.CoreError, match=_CHANGED_INDEX):
        api.code_search("calculate", answer="complete")


@pytest.mark.parametrize("operation", ["change_impact", "compare_graphs"])
def test_a_comparison_checks_again_at_its_end(
    root: Path, api: _CodeTools, monkeypatch: pytest.MonkeyPatch, operation: str
) -> None:
    ask = {"change_impact": api.change_impact, "compare_graphs": api.compare_graphs}[operation]
    ask()
    step = "paths" if operation == "change_impact" else "compare"
    real = getattr(impact, step)

    def edit(*args: object, **kwargs: object) -> object:
        result = real(*args, **kwargs)
        add(root, "brand_new")
        return result

    monkeypatch.setattr(impact, step, edit)
    with pytest.raises(ValueError, match="worktree changed during the comparison"):
        ask()


def test_an_edit_during_the_check_is_not_older_than_the_check(
    root: Path, api: _CodeTools, monkeypatch: pytest.MonkeyPatch
) -> None:
    api.code_search("calculate", answer="complete")
    real = current_store.exchange
    edited: list[str] = []

    def spy(binary: str, kind: str, request: bytes, *args: object, **kwargs: object):
        reply = real(binary, kind, request, *args, **kwargs)
        if kind == "check-identity" and not edited:
            add(root, "brand_new")
            edited.append(datetime.now(UTC).isoformat())
        return reply

    monkeypatch.setattr(current_store, "exchange", spy)
    found = api.code_search("calculate")
    # The answer does not hold the edit, so its time must precede the edit.
    assert found["freshness_checked_at"] < edited[0]
    assert names(api.code_search("brand_new")) == ["brand_new"]
