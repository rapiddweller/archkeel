# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each query checks the project inputs once, and no check serves a second query (AD-4463)."""

import hashlib
import json
import os
import shutil
import subprocess
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import ExitStack
from datetime import UTC, datetime
from pathlib import Path

import pytest
from mcp_support import python_project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code import impact
from archkeel.explorer.code.operations import _CodeTools, open_code_tools
from archkeel.explorer.publish import current_store
from archkeel.git.repository import prepare_disposable_git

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


def git(root: Path, *args: str) -> None:
    subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)


def same_size_and_time(root: Path) -> None:
    logic = root / "src/app/logic.py"
    before = logic.stat()
    logic.write_text(logic.read_text().replace("def calculate(", "def calculatf("))
    os.utime(logic, ns=(before.st_atime_ns, before.st_mtime_ns))
    after = logic.stat()
    assert (after.st_size, after.st_mtime_ns) == (before.st_size, before.st_mtime_ns)


def ignored(root: Path) -> None:
    (root / ".gitignore").write_text("src/app/extra.py\n")


def not_ignored(root: Path) -> None:
    (root / ".gitignore").write_text("")


def nested_ignored(root: Path) -> None:
    (root / "src/app/.gitignore").write_text("extra.py\n")


def nested_not_ignored(root: Path) -> None:
    (root / "src/app/.gitignore").write_text("!extra.py\n")


def other_branch(root: Path) -> None:
    git(root, "checkout", "-q", "other")


EDITS: dict[str, tuple[Callable[[Path], object], str, bool]] = {
    # The edit after the warm searches, the searched name, and whether it exists after the edit.
    "new_file": (lambda root: add(root, "brand_new"), "brand_new", True),
    "same_size_and_time": (same_size_and_time, "calculatf", True),
    "deleted_file": (lambda root: (root / "src/app/logic.py").unlink(), "calculate", False),
    "gitignore_hides_a_file": (ignored, "in_extra", False),
    "gitignore_shows_a_file": (not_ignored, "in_extra", True),
    "nested_gitignore_hides_a_file": (nested_ignored, "in_extra", False),
    "nested_gitignore_shows_a_file": (nested_not_ignored, "in_extra", True),
    "branch_change": (other_branch, "on_other", True),
}


@pytest.mark.parametrize("answer", ["first", "complete"])
@pytest.mark.parametrize("case", EDITS)
def test_repeated_searches_see_the_edit_at_once(
    root: Path, release_core: Path, case: str, answer: str
) -> None:
    edit, name, exists = EDITS[case]
    if case == "branch_change":
        git(root, "checkout", "-q", "-b", "other")
        add(root, "on_other")
        git(root, "add", "-A")
        git(root, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "x")
        git(root, "checkout", "-q", "-")
    if "gitignore" in case:
        add(root, "in_extra")
        (ignored if exists else not_ignored)(root)
    with ExitStack() as first, ExitStack() as second:
        # Two sessions of one project: each one must see the edit without the other one.
        sessions = [
            open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
            for lease in (first, second)
        ]
        before = [] if exists else [name]
        for session in sessions:
            assert names(session.code_search(name, answer="complete")) == before
            assert names(session.code_search(name, answer=answer)) == before
        edit(root)
        after = [name] if exists else []
        for session in sessions:
            assert names(session.code_search(name, answer=answer)) == after


def test_a_new_project_file_adds_its_project(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Without a configuration, the project files that Git lists select the projects."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    for name in ("first", "second"):
        package = root / name / "src" / name
        package.mkdir(parents=True)
        (package / "__init__.py").write_text(f"def in_{name}():\n    return 1\n")
    manifest = '[project]\nname = "{}"\nversion = "1"\n'
    (root / "first/pyproject.toml").write_text(manifest.format("first"))
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert names(api.code_search("in_first", answer="complete")) == ["in_first"]
        assert names(api.code_search("in_second")) == []
        (root / "second/pyproject.toml").write_text(manifest.format("second"))
        assert names(api.code_search("in_second")) == ["in_second"]
        (root / "second/pyproject.toml").unlink()
        assert names(api.code_search("in_second")) == []


def test_two_sessions_answer_at_the_same_time(root: Path, release_core: Path) -> None:
    with ExitStack() as first, ExitStack() as second, ThreadPoolExecutor(2) as pool:
        sessions = [
            open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
            for lease in (first, second)
        ]
        for name in ("one", "two", "three"):
            add(root, name)
            found = pool.map(lambda api, name=name: api.code_search(name), sessions)
            assert [names(answer) for answer in found] == [[name], [name]]


def test_two_sessions_complete_answer_at_the_same_time(root: Path, release_core: Path) -> None:
    """Issue #3362: concurrent complete searches must not block on each other's store lease."""
    with ExitStack() as first, ExitStack() as second, ThreadPoolExecutor(2) as pool:
        sessions = [
            open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
            for lease in (first, second)
        ]
        for name in ("alpha", "beta", "gamma", "delta"):
            add(root, name)
            found = pool.map(
                lambda api, name=name: api.code_search(name, answer="complete"), sessions
            )
            assert [names(answer) for answer in found] == [[name], [name]]


def test_store_evicted_before_pinning_rebuilds_cleanly(
    root: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A store evicted between probe and lease acquisition falls back to publication."""
    project = ProjectRoot.of(root, None)
    with ExitStack() as warm:
        first = current_store.current_store(
            project, release_core, discovery=True, code_layer=True, lease=warm
        )
        assert first.code_path is not None
        code_path = first.code_path

    check = current_store.probe_identity(project, release_core, system=False)
    assert check.base_state is current_store.StoreState.FRESH
    assert check.code_state is current_store.StoreState.FRESH

    real_lease = current_store.snapshot_lease
    evicted = False

    def evict_before_pin(path: Path):
        nonlocal evicted
        if not evicted and path == code_path and code_path.is_file():
            code_path.unlink()
            evicted = True
        return real_lease(path)

    monkeypatch.setattr(current_store, "snapshot_lease", evict_before_pin)
    with ExitStack() as lease:
        rebuilt = current_store.current_store(
            project, release_core, discovery=True, code_layer=True, check=check, lease=lease
        )
        assert evicted
        assert rebuilt.code_path == code_path
        assert code_path.is_file()


@pytest.mark.skipif(os.name == "nt", reason="Windows locks a running binary")
def test_a_core_that_changes_during_a_session_is_refused(
    root: Path, release_core: Path, tmp_path: Path
) -> None:
    bundled = tmp_path / "_native" / release_core.name
    bundled.parent.mkdir()
    shutil.copy2(release_core, bundled)
    digest = hashlib.sha256(bundled.read_bytes()).hexdigest()
    bundled.with_name(bundled.name + ".sha256").write_text(digest, encoding="ascii")
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), bundled, False, None, lease)
        assert names(api.code_search("calculate", answer="complete")) == ["calculate"]
        assert names(api.code_search("calculate")) == ["calculate"]
        other = bundled.with_name("other")
        shutil.copy2(bundled, other)
        with other.open("r+b") as stream:
            stream.seek(-1, os.SEEK_END)
            last = stream.read(1)[0]
            stream.seek(-1, os.SEEK_END)
            stream.write(bytes([last ^ 1]))
        other.replace(bundled)
        with pytest.raises(current_store.CoreError, match="digest does not match"):
            api.code_search("calculate")
