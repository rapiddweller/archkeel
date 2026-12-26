# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe Rust caller and closure navigation without a Cargo build."""

import json
import os
from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.publish import current_store
from archkeel.git.repository import prepare_disposable_git


def rust_navigation_repo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, text: str) -> Path:
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "Cargo.toml").write_text('[package]\nname="app"\nversion="0.1.0"\nedition="2021"\n')
    (root / "archkeel.toml").write_text('[scan]\nlanguage="rust"\nroots=["."]\nnamespace="app"\n')
    (root / "src/lib.rs").write_text("fn helper() {}\npub fn execute() {\n" + text + "\n}\n")
    prepare_disposable_git(root)
    return root


def test_rust_navigation_preserves_both_call_sites_without_a_build(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();\n    helper();")
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        helper = api.code_search("helper", answer="complete")
        assert helper["coverage"]["statically_resolved_calls"] == 2
        assert helper["coverage"]["source_candidates"] == 0
        (target,) = helper["items"]
        (source,) = api.code_search("execute", answer="complete")["items"]
        for symbol, direction in [(target, "in"), (source, "out")]:
            result = api.call_paths(symbol["id"], helper["snapshot"], direction=direction)
            sites = [step for row in result["items"] for step in row["calls"]]
            assert len(sites) == 2, result
            assert {step["locations"][0]["line"] for step in sites} == {3, 4}
            for step in sites:
                assert step["caller"] == source["id"]
                assert step["callee"] == target["id"]
                assert step["resolution"] == "resolved"


def test_rust_closure_callers_round_trip(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    text = "let _ = helper;\nhelper();\nlet _ = (|| helper(), || || helper());"
    root = rust_navigation_repo(tmp_path, monkeypatch, text)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        helper = api.code_search("helper", answer="complete")
        (target,) = helper["items"]
        inbound = api.call_paths(target["id"], helper["snapshot"], direction="in")
        calls = [step for row in inbound["items"] for step in row["calls"]]
        assert len(calls) == len({step["caller"] for step in calls}) == 3
        assert sorted(step["locations"][0]["line"] for step in calls) == [4, 5, 5]
        found = api.code_search("execute", answer="complete")["items"]
        (outer,) = [row["id"] for row in found if row["name"].endswith(".execute")]
        assert [s["locations"][0]["line"] for s in calls if s["caller"] == outer] == [4]
        for step in calls:
            expected = "resolved" if step["caller"] == outer else "source_candidate"
            assert step["resolution"] == expected and step["callee"] == target["id"]
            out = api.call_paths(step["caller"], helper["snapshot"], direction="out")
            assert [call for row in out["items"] for call in row["calls"]] == [step]


def test_rust_method_candidate_stays_distinct_from_a_written_call(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();\n    S.helper();")
    source = root / "src/lib.rs"
    source.write_text("struct S;\nimpl S {fn helper(&self) {}}\n" + source.read_text())
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        result = api.code_search("execute", answer="complete")
        (execute,) = result["items"]
        out = api.call_paths(execute["id"], result["snapshot"], direction="out")
        assert sorted(
            (step["locations"][0]["line"], step["callee_name"], step["resolution"])
            for row in out["items"]
            for step in row["calls"]
        ) == [(5, "app.app.helper", "resolved"), (6, "app.app.S.helper", "source_candidate")]


def test_the_code_index_keeps_written_links_without_rust_analyzer(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The Code store once replaced each linked Rust call of the Base store (#3086)."""
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();\n    S.method();")
    source = root / "src/lib.rs"
    source.write_text(
        source.read_text()
        + "struct S;\nimpl S { fn method(&self) {} }\n"
        + "#[cfg(test)]\nmod tests {\n    #[test]\n    fn case() { super::execute(); }\n}\n"
    )
    exchange = current_store.exchange

    def without_navigation(binary: str, kind: str, request: bytes, **options: object):
        body = json.loads(request) | {"rust_navigation": False}
        return exchange(binary, kind, json.dumps(body).encode(), **options)

    monkeypatch.setattr(current_store, "exchange", without_navigation)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("", file="src/lib.rs", scope="calls", answer="complete")
        calls = {row["expression"]: row for row in found["items"]}
        assert calls["helper"]["resolution"] == "resolved"
        assert calls["helper"]["callee"].startswith("definition:")
        assert calls["super::execute"]["resolution"] == "resolved"
        # The syntax alone does not name the type of a receiver.
        assert calls["method"]["resolution"] == "unresolved"
        assert calls["method"]["callee"] is None


posix_tools = pytest.mark.skipif(os.name == "nt", reason="the test tool is a POSIX shell script")


@pytest.fixture
def tools(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """An own directory for `cargo` and `rustup` at the start of `PATH`."""
    directory = tmp_path / "bin"
    directory.mkdir()
    monkeypatch.setenv("PATH", str(directory), prepend=os.pathsep)
    return directory


def install(tools: Path, name: str, body: str) -> None:
    (tools / name).write_text(f"#!/bin/sh\n{body}\n")
    (tools / name).chmod(0o755)


@posix_tools
def test_each_query_asks_the_tools_again(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, tools: Path
) -> None:
    """No query uses an earlier answer. A tool that fails or is missing gives another key."""
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();")
    with ExitStack() as lease:
        index = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease).index
        install(tools, "rustup", "exit 1")
        install(tools, "cargo", 'echo "cargo 1.0.0"')
        first = index.check().identity()
        assert index.check().identity() == first
        install(tools, "cargo", 'echo "cargo 2.0.0"')
        second = index.check().identity()
        install(tools, "cargo", "exit 3")
        failed = index.check().identity()
        monkeypatch.setenv("PATH", str(tmp_path / "empty"))
        missing = index.check().identity()
        assert len({first, second, failed, missing}) == 4
        monkeypatch.setenv("PATH", str(tools))
        install(tools, "cargo", 'echo "cargo 1.0.0"')
        assert index.check().identity() == first


@posix_tools
@pytest.mark.parametrize("language", ["rust", "python"])
def test_only_a_rust_project_starts_the_rust_tools(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    tools: Path,
    language: str,
) -> None:
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();")
    if language == "python":
        fixture = root / "tests/fixtures/x"
        fixture.mkdir(parents=True)
        (root / "Cargo.toml").rename(fixture / "Cargo.toml")
        (root / "src/app.py").write_text("def execute():\n    return 1\n")
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage="python"\nroots=["src"]\nnamespace="app"\n'
        )
    log = tmp_path / "log"
    for name in ("cargo", "rustup"):
        install(tools, name, f'echo {name} >> "{log}"; exit 1')
    with ExitStack() as lease:
        index = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease).index
        log.unlink(missing_ok=True)
        index.check()
    started = set(log.read_text().split()) if log.exists() else set()
    assert started == ({"cargo", "rustup"} if language == "rust" else set())


@pytest.mark.parametrize("staged", [False, True])
def test_changed_navigation_inputs_replace_only_code(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, staged: bool
) -> None:
    root = rust_navigation_repo(tmp_path, monkeypatch, "    helper();")
    (root / ".gitignore").write_text("/Cargo.lock\n")
    lock = root / "Cargo.lock"
    lock.write_text('version = 4\n\n[[package]]\nname = "app"\nversion = "0.1.0"\n')
    project = ProjectRoot.of(root, None)
    with ExitStack() as lease:
        api = open_code_tools(project, release_core, False, None, lease)
        analysis = api.index

        def files() -> tuple[Path, Path]:
            if staged:
                return analysis._staged_index(project, lease, False, "before", "local", "rev").files
            return analysis.current(analysis.check())

        base, code = files()
        if not staged:
            old = api.code_search("execute")["snapshot"]
        lock.write_text(lock.read_text() + "# revised lock\n")
        new_base, new_code = files()
        assert new_base != base
        assert new_code != code
        assert files() == (new_base, new_code)
        if not staged:
            result = api.code_search("execute")
            new = result["snapshot"]
            assert old != new
            assert analysis._bound(old) == (base, code)
            assert analysis._bound(new) == (new_base, new_code)
            symbol = result["items"][0]["id"]
            with pytest.raises(ValueError, match="code snapshot changed"):
                api.call_paths(symbol, old)
            assert api.call_paths(symbol, new)["snapshot"] == new
