# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A code index navigates only on request, and an answer without navigation says so (AD-2968)."""

from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.git.repository import prepare_disposable_git

_GAP = "navigation_not_requested"


@pytest.fixture(autouse=True)
def private_cache(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))


def _rust_project(root: Path) -> ProjectRoot:
    (root / "src").mkdir(parents=True)
    (root / "Cargo.toml").write_text('[package]\nname="app"\nversion="0.1.0"\nedition="2021"\n')
    (root / "src/lib.rs").write_text(
        "struct S;\nimpl S {\n    fn helper(&self) {}\n}\npub fn execute() {\n    S.helper();\n}\n"
    )
    prepare_disposable_git(root)
    return ProjectRoot.of(root, None)


def test_a_missing_caller_names_the_request_and_the_request_finds_it(
    tmp_path: Path, release_core: Path
) -> None:
    project = _rust_project(tmp_path / "repo")
    with ExitStack() as lease:
        api = open_code_tools(project, release_core, False, None, lease)
        found = api.code_search("helper")
        (helper,) = found["items"]
        silent = api.call_paths(helper["id"], found["snapshot"])
        assert [row["role"] for row in silent["items"]] == ["seed"]
        assert _GAP in silent["gaps"]
        assert "request_navigation" in silent["coverage"]["next_action"]
        (limit,) = silent["coverage"]["call_coverage_limitations"]
        assert limit["reason"].startswith("Rust navigation not requested")

        requested = api.request_navigation()
        assert _GAP not in requested["gaps"]
        assert "next_action" not in requested["coverage"]
        with pytest.raises(ValueError, match="code snapshot changed"):
            api.call_paths(helper["id"], found["snapshot"])
        (helper,) = api.code_search("helper")["items"]
        answer = api.call_paths(helper["id"], requested["snapshot"])
        (caller,) = [row for row in answer["items"] if row["role"] == "caller"]
        assert caller["symbol"]["name"].endswith(".execute")
        assert caller["calls"][0]["resolution"] == "source_candidate"
        assert _GAP not in answer["gaps"]


def test_a_store_of_one_kind_never_serves_the_other(tmp_path: Path, release_core: Path) -> None:
    project = _rust_project(tmp_path / "repo")

    def open_index(navigate: bool) -> tuple[str, bool]:
        with ExitStack() as lease:
            api = open_code_tools(project, release_core, False, None, lease)
            answer = api.request_navigation() if navigate else api.code_search("helper")
            return answer["snapshot"], _GAP in answer["gaps"]

    navigated = open_index(True)
    plain = open_index(False)
    assert navigated[0] != plain[0]
    assert (navigated[1], plain[1]) == (False, True)
    # Both stores exist now. Each request still selects its own.
    assert open_index(True) == navigated
    assert open_index(False) == plain


def test_both_sides_of_a_comparison_follow_the_request(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    project = _rust_project(root)
    source = root / "src/lib.rs"
    source.write_text(source.read_text().replace("(&self) {}", "(&self) { let _ = 1; }"))
    with ExitStack() as lease:
        api = open_code_tools(project, release_core, False, None, lease)
        for requested in (False, True):
            if requested:
                api.request_navigation()
            delta = api.change_impact()
            for side in ("before", "after"):
                assert (_GAP in delta[side]["gaps"]) is not requested
                callers = [
                    row
                    for row in delta["items"]
                    if row.get("side") == side and row["role"] == "caller"
                ]
                assert len(callers) == int(requested), delta


def test_a_project_without_rust_has_no_request_to_make(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    (root / "app").mkdir(parents=True)
    (root / "app/__init__.py").write_text("def helper():\n    pass\n\ndef run():\n    helper()\n")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="python"\nroots=["app"]\nnamespace="app"\n'
    )
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        before = api.code_search("helper")
        assert _GAP not in before["gaps"]
        assert api.request_navigation()["snapshot"] == before["snapshot"]
