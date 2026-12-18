# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe the public code tools against the actual Core and a Git worktree."""

import asyncio
import json
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from pathlib import Path
from unittest.mock import patch

import pytest
from mcp_support import PYTHON_LOGIC, client_for, python_project, wait_for_snapshot
from rustc_dev_support import use_worker_facts_cache

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreRefused
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.snapshot import core_explorer_identity as identity
from archkeel.git.repository import prepare_disposable_git


def test_code_stdio(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--discovery") as client:
            info = await wait_for_snapshot(client, root)
            assert info["worktree_match"] is True
            assert {"code_search", "code_source", "call_paths", "change_impact"} <= set(
                info["available_tools"]
            )
            args = {"text": "calculate"}
            found = (await client.call_tool("code_search", args)).structured_content
            (seed,) = found["items"]
            snapshot = found["snapshot"]
            source = {"snapshot": snapshot, "reference": seed["reference"]}
            excerpt = (await client.call_tool("code_source", source)).structured_content
            assert excerpt["path"] == "src/app/logic.py" and excerpt["line"] == 1
            assert (seed["path"], seed["line"], seed["end_line"]) == ("src/app/logic.py", 1, 2)
            outline = (
                await client.call_tool("code_search", {"file": "src/app/logic.py", "text": ""})
            ).structured_content
            assert [r["line"] for r in outline["items"]] == [1, 5]
            calls = (
                await client.call_tool(
                    "code_search",
                    {"text": "calculate", "scope": "calls", "file": "tests/test_logic.py"},
                )
            ).structured_content
            (site,) = calls["items"]
            assert site["line"] == 5 and site["callee"] == seed["id"]
            code = (
                await client.call_tool(
                    "code_source",
                    {"snapshot": snapshot, "reference": site["reference"], "start": 5, "limit": 1},
                )
            ).structured_content
            assert code["lines"] == ["    assert calculate() == 1"]
            found_tests = (
                await client.call_tool("code_search", {"text": "", "scope": "tests"})
            ).structured_content
            assert {r["name"].split(".")[-1] for r in found_tests["items"]} == {
                "test_direct",
                "test_indirect",
                "test_unrelated",
            }
            query = {"symbol": seed["id"], "snapshot": snapshot}
            traced = (await client.call_tool("call_paths", query)).structured_content
            tests = {
                row["symbol"]["name"].split(".")[-1]: row
                for row in traced["items"]
                if row["symbol"]["is_test"]
            }
            assert set(tests) == {"test_direct", "test_indirect"}, traced
            assert [step["locations"][0]["line"] for step in tests["test_indirect"]["calls"]] == [
                9,
                6,
            ]
            limited = (
                await client.call_tool("call_paths", query | {"depth": 1})
            ).structured_content
            assert "depth_limit" in limited["gaps"]
            outbound = {
                "symbol": tests["test_indirect"]["symbol"]["id"],
                "snapshot": snapshot,
                "direction": "out",
            }
            result = (await client.call_tool("call_paths", outbound)).structured_content
            assert any(r["symbol"]["id"] == seed["id"] for r in result["items"])
            first = (
                await client.call_tool("code_search", {"text": "", "limit": 1})
            ).structured_content
            assert first["snapshot"] == snapshot and first["next_cursor"]
            logic.write_text(PYTHON_LOGIC.replace("return 1", "return 2"))
            page = {"text": "", "cursor": first["next_cursor"]}
            assert (await client.call_tool("code_search", page)).structured_content[
                "snapshot"
            ] == snapshot
            assert (await client.call_tool("code_source", source, raise_on_error=False)).is_error
            await asyncio.sleep(2.05)
            fresh = (await client.call_tool("code_search", args)).structured_content
            assert fresh["snapshot"] != snapshot
            assert (await client.call_tool("code_search", page, raise_on_error=False)).is_error
            impact = (await client.call_tool("change_impact", {})).structured_content
            assert impact["after"]["snapshot"] == fresh["snapshot"]
            assert impact["files"] == 1
            for side in ("before", "after"):
                assert {
                    r["symbol"]["name"].split(".")[-1]
                    for r in impact["items"]
                    if r.get("side") == side and r["symbol"]["is_test"]
                } == set(tests), impact
            assert (await client.call_tool("verdict", {})).structured_content.get("status") is None

    asyncio.run(drive())


def test_untracked_rename_and_removed_body(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)
    now_mono = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now_mono[0])
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        with ThreadPoolExecutor(max_workers=2) as pool:
            initial, second = pool.map(api.code_search, ("calculate", "helper"))
        assert initial["snapshot"] == second["snapshot"]
        extra = root / "src/app/extra.py"
        extra.write_text("def calculate():\n    return 22\n")
        assert api.code_search("calculate")["snapshot"] == initial["snapshot"]
        now_mono[0] += 2.1
        both = api.code_search("calculate")
        assert len(both["items"]) == 2 and initial["snapshot"] != both["snapshot"]
        for item in both["items"]:
            calls = api.call_paths(item["id"], both["snapshot"])
            if calls["items"][0]["symbol"]["location"]["path"] == "src/app/extra.py":
                assert len(calls["items"]) == 1
        extra.rename(root / "src/app/moved.py")
        now_mono[0] += 2.1
        assert api.code_search("calculate")["snapshot"] != both["snapshot"]
        logic.write_text("")
        delta = api.change_impact(changed_file="src/app/logic.py")
        assert delta["files"] == 1
        assert delta["before"]["code_source_available"] is False
        assert delta["after"]["code_source_available"] is True
        assert any(
            row.get("side") == "before" and row["symbol"]["is_test"] for row in delta["items"]
        )
        assert not any(
            row.get("side") == "after" and row["symbol"]["is_test"] for row in delta["items"]
        )


def test_literal_import_uses_the_same_package_as_static_imports(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    (root / "pkg").mkdir(parents=True)
    (root / "archkeel.toml").write_text('[scan]\nlanguage="python"\nnamespace=""\nroots=["."]\n')
    (root / "pkg/__init__.py").write_text("")
    (root / "pkg/sub.py").write_text("def calculate():\n    return 3\n")
    (root / "caller.py").write_text(
        "import importlib\nmodule = importlib.import_module('pkg.sub')\n"
    )
    prepare_disposable_git(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        result = api.code_search("calculate")
        assert result["items"][0]["name"] == "pkg.sub.calculate"


@pytest.mark.parametrize("language", ["rust", "typescript"])
def test_changed_body_reaches_only_direct_and_indirect_tests(
    language: str,
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    if language == "rust":
        use_worker_facts_cache(tmp_path, monkeypatch)
        monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
        name = "src/lib.rs"
        (root / "Cargo.toml").write_text('[package]\nname="app"\nversion="0.1.0"\nedition="2021"\n')
        (root / "Cargo.lock").write_text(
            'version = 3\n\n[[package]]\nname="app"\nversion="0.1.0"\n'
        )
        scan = 'language="rust"\nroots=["."]\nnamespace="app"\n'
        source = """pub fn calculate() -> i32 {
    42
}

#[cfg(test)]
mod tests {
    fn helper() { super::calculate(); }
    #[test]
    fn direct() { super::calculate(); }
    #[test]
    fn indirect() { helper(); }
    #[test]
    fn unrelated() {}
}
"""
    else:
        name = "src/logic.ts"
        scan = 'language="typescript"\nroots=["src"]\nnamespace="app"\ntsconfig="tsconfig.json"\n'
        (root / "tsconfig.json").write_text(
            '{"include":["src/**/*.ts"], "exclude":["**/*.test.ts"]}'
        )
        source = """export function calculate() {
    return 42;
}
"""
        (root / "src/logic.test.ts").write_text("""import { test } from 'node:test';
import { calculate } from './logic';
function helper() { return calculate(); }
test('direct', () => calculate());
test('indirect', () => helper());
test('unrelated', () => 1);
""")
    (root / "archkeel.toml").write_text("[scan]\n" + scan)
    (root / name).write_text(source)
    prepare_disposable_git(root)
    (root / name).write_text(source.replace("42", "43"))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        result = api.change_impact()
        focused = api.change_impact(tests_only=True, limit=1)
        assert focused["total_returned_by_scan"] == 4
        with pytest.raises(ValueError, match="arguments changed"):
            api.change_impact(cursor=focused["next_cursor"])
        for side in ("before", "after"):
            assert focused[side]["snapshot"] == result[side]["snapshot"]
            assert focused[side]["affected_tests"] == 2
            cases = {
                row["symbol"]["name"].split(".")[-1]: len(row["calls"])
                for row in result["items"]
                if row.get("side") == side and row["symbol"]["is_test"]
            }
            assert cases == {"direct": 1, "indirect": 2}, result


def test_compiler_binding_requires_current_configuration(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    now_mono = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now_mono[0])
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="typescript"\nroots=["src"]\nnamespace="app"\ntsconfig="tsconfig.json"\n'
    )
    config = root / "tsconfig.json"
    config.write_text('{"compilerOptions":{"strict":true}}')
    (root / "src/model.ts").write_text(
        "class Base { run() {} }\nclass Child extends Base { override run() {} }\n"
        "export function invoke(x: Base) { x.run(); }\n"
        "function local() {}\nlocal = () => {};\nfunction call() { local(); }\n"
        "class Factory { static create = () => 1; }\n"
        "Factory.create = () => 2; const make = Factory.create;\n"
        "function build() { return make(); }\n"
    )
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        for text in ("x.run", "local", "make"):
            lookup = api.code_search(text, scope="calls")
            assert lookup["coverage"]["source_candidates"] == 3
            assert lookup["coverage"]["unlinked_calls"] == 0
            (site,) = lookup["items"]
            assert site["resolution"] == "source_candidate", site
            assert site["reason"] and site["line"] and site["reference"]
        config.write_text('{"compilerOptions":{"importsNotUsedAsValues":"preserve"}}')
        now_mono[0] += 2.1
        with pytest.raises(CoreRefused, match="TS5023.*importsNotUsedAsValues"):
            api.code_search("invoke")
        config.write_text('{"extends":"./missing.json"}')
        now_mono[0] += 2.1
        with pytest.raises(CoreRefused, match=r"TS5083.*\./missing\.json"):
            api.code_search("invoke")


def test_constructed_receiver_requires_unmodified_lookup(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)
    logic.write_text("""
class Base:
    def run(self):
        return 1

class Good(Base):
    pass

class Replaced(Base):
    def __init__(self):
        self.run = lambda: 2

class Hook(Base):
    def __getattribute__(self, key):
        return lambda: 3
""")
    (root / "tests/__init__.py").write_text("")
    (root / "tests/helpers.py").write_text("""
def test_helper():
    return 42
""")
    (root / "tests/test_logic.py").write_text("""
from app.logic import Good, Replaced, Hook
from tests.helpers import test_helper

def test_good():
    client = Good()
    return client.run()

def test_replaced():
    client = Replaced()
    return client.run()

def test_hook():
    client = Hook()
    return client.run()
""")

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--code") as client:
            info = (await client.call_tool("session_info", {})).structured_content
            assert info["session_mode"] == "code" and "scan_state" not in info
            assert info["capabilities"]["code_analysis"] is True
            assert info["capabilities"]["verification_queries"] is False
            search = (
                await client.call_tool("code_search", {"text": "Base.run"})
            ).structured_content
            (seed,) = search["items"]
            query = {"symbol": seed["id"], "snapshot": search["snapshot"]}
            result = (await client.call_tool("call_paths", query)).structured_content
            tests = [row for row in result["items"] if row["symbol"]["is_test"]]
            (good,) = tests
            assert good["symbol"]["name"] == "tests.test_logic.test_good"
            assert good["calls"][0]["binding"]["kind"] == "constructed"
            assert "source_only_paths" in result["gaps"]
            assert result["coverage"]["test_definitions"] == 3

    asyncio.run(drive())


@pytest.mark.parametrize("allow_js", [False, True])
def test_compiler_selects_siblings_and_git_tests(
    tmp_path: Path, release_core: Path, allow_js: bool
) -> None:
    root = tmp_path / "repo"
    for folder in ("src", "shared", "tests", "other"):
        (root / folder).mkdir(parents=True)
    (root / "tsconfig.json").write_text(
        json.dumps({"compilerOptions": {"allowJs": allow_js}, "include": ["src", "shared"]})
    )
    for folder in ("src", "shared", "other"):
        (root / folder / "entry.ts").write_text("export function entry() { return 1; }")
    for suffix in ("ts", "js"):
        (root / f"tests/{suffix}.test.{suffix}").write_text(
            'import {test} from "node:test"; import {entry} from "../shared/entry";\n'
            'test("example", () => entry());'
        )
    (root / "tests/types.d.ts").write_text("declare function entry(): number;")
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert {v["path"] for v in api.code_search("entry")["items"]} == {
            "src/entry.ts",
            "shared/entry.ts",
        }
        expected = {"tests/ts.test.ts"}
        if allow_js:
            expected.add("tests/js.test.js")
        assert {v["path"] for v in api.code_search("", scope="tests")["items"]} == expected
        assert {v["path"] for v in api.code_search("entry", scope="calls")["items"]} == expected


def test_compiler_gap_is_stable_across_git_copies(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "tsconfig.json").write_text('{"compilerOptions":{"rootDir":"src"},"include":["src"]}')
    (root / "src/entry.ts").write_text("export function entry() {}")
    (root / "other.test.ts").write_text('import {entry} from "./src/entry"; entry();')
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        delta = api.change_impact()
        (gap,) = delta["before"]["coverage"]["collection_gaps"]
        assert "TS6059" in gap["reason"] and "other.test.ts" in gap["reason"]
        assert delta["after"]["coverage"]["collection_gaps"] == [gap]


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
        helper = api.code_search("helper")
        (target,) = helper["items"]
        (source,) = api.code_search("execute")["items"]
        for symbol, direction in [(target, "in"), (source, "out")]:
            result = api.call_paths(symbol["id"], helper["snapshot"], direction=direction)
            sites = [step for row in result["items"] for step in row["calls"]]
            assert len(sites) == 2, result
            assert {step["locations"][0]["line"] for step in sites} == {3, 4}
            for step in sites:
                assert step["caller"] == source["id"]
                assert step["callee"] == target["id"]
                assert step["resolution"] == "source_candidate"


def test_rust_closure_callers_round_trip(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    text = "let _ = helper;\nhelper();\nlet _ = (|| helper(), || || helper());"
    root = rust_navigation_repo(tmp_path, monkeypatch, text)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        helper = api.code_search("helper")
        (target,) = helper["items"]
        inbound = api.call_paths(target["id"], helper["snapshot"], direction="in")
        calls = [step for row in inbound["items"] for step in row["calls"]]
        assert len(calls) == len({step["caller"] for step in calls}) == 3
        assert sorted(step["locations"][0]["line"] for step in calls) == [4, 5, 5]
        found = api.code_search("execute")["items"]
        (outer,) = [row["id"] for row in found if row["name"].endswith(".execute")]
        assert [s["locations"][0]["line"] for s in calls if s["caller"] == outer] == [4]
        for step in calls:
            assert step["resolution"] == "source_candidate" and step["callee"] == target["id"]
            out = api.call_paths(step["caller"], helper["snapshot"], direction="out")
            assert [call for row in out["items"] for call in row["calls"]] == [step]


def test_cargo_refusal_reaches_code_tools(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "src/lib.rs").write_text("pub fn entry() {}")
    (root / "Cargo.toml").write_text(
        '[package]\nname="app"\nversion="0.1.0"\nedition="2024"\n[dev_dependencies]\n'
    )
    prepare_disposable_git(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    use_worker_facts_cache(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("entry")
        (item,) = found["items"]
        gap = found["coverage"]["collection_gaps"][0]
        assert gap["id"] and "cargo check failed" in gap["reason"] and "part" in gap
        traced = api.call_paths(item["id"], found["snapshot"])
        assert traced["coverage"]["collection_gaps"] == [gap]


def test_code_index_hashes_inputs_at_publication_and_reuse(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)
    # The digest cache would hide the reads that this test counts.
    monkeypatch.setattr(identity, "_DIGESTS", {})
    monkeypatch.setattr(identity, "_POSIX", False)
    now_mono = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now_mono[0])
    with ExitStack() as lease:
        digest = patch.object(identity, "_file_digest", wraps=identity._file_digest)
        reads = lease.enter_context(digest).call_args_list
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        first = api.code_search("calculate")
        assert sum(c.args[0] == release_core for c in reads) == 2
        assert api.code_search("helper")["snapshot"] == first["snapshot"]
        assert sum(c.args[0] == release_core for c in reads) == 2
        now_mono[0] += 2.1
        assert api.code_search("helper")["snapshot"] == first["snapshot"]
        assert sum(c.args[0] == release_core for c in reads) == 3
        writer = publisher.repository_writer

        @contextmanager
        def change(path: Path) -> Iterator[None]:
            with writer(path):
                yield
            logic.write_text("def latest(): pass")

        monkeypatch.setattr(publisher, "repository_writer", change)
        logic.write_text("def changed(): pass")
        now_mono[0] += 2.1
        with pytest.raises(ValueError, match="sources changed"):
            api.code_search("changed")
