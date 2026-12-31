# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe the public code tools against the actual Core and a Git worktree."""

import asyncio
import json
import re
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

import pytest
from mcp_support import PYTHON_LOGIC, client_for, python_project, wait_for_snapshot
from rustc_dev_support import use_worker_facts_cache

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError, CoreRefused
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.publish import current_store as identity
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
            args = {"text": "calculate", "answer": "complete"}
            found = (await client.call_tool("code_search", args)).structured_content
            (seed,) = found["items"]
            snapshot = found["snapshot"]
            source = {"snapshot": snapshot, "reference": seed["reference"]}
            excerpt = (await client.call_tool("code_source", source)).structured_content
            assert excerpt["path"] == "src/app/logic.py" and excerpt["line"] == 1
            assert (seed["path"], seed["line"], seed["end_line"]) == ("src/app/logic.py", 1, 2)
            outline = (
                await client.call_tool(
                    "code_search", {"file": "src/app/logic.py", "text": "", "answer": "complete"}
                )
            ).structured_content
            assert [r["line"] for r in outline["items"]] == [1, 5]
            calls = (
                await client.call_tool(
                    "code_search",
                    {
                        "text": "calculate",
                        "scope": "calls",
                        "file": "tests/test_logic.py",
                        "answer": "complete",
                    },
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
                await client.call_tool(
                    "code_search", {"text": "", "limit": 1, "answer": "complete"}
                )
            ).structured_content
            assert first["snapshot"] == snapshot and first["next_cursor"]
            logic.write_text(PYTHON_LOGIC.replace("return 1", "return 2"))
            page = {"text": "", "cursor": first["next_cursor"]}
            assert (await client.call_tool("code_search", page)).structured_content[
                "snapshot"
            ] == snapshot
            assert (await client.call_tool("code_source", source, raise_on_error=False)).is_error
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
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        with ThreadPoolExecutor(max_workers=2) as pool:
            initial, second = pool.map(
                lambda text: api.code_search(text, answer="complete"), ("calculate", "helper")
            )
        assert initial["snapshot"] == second["snapshot"]
        extra = root / "src/app/extra.py"
        extra.write_text("def calculate():\n    return 22\n")
        both = api.code_search("calculate", answer="complete")
        assert len(both["items"]) == 2 and initial["snapshot"] != both["snapshot"]
        for item in both["items"]:
            calls = api.call_paths(item["id"], both["snapshot"])
            if calls["items"][0]["symbol"]["location"]["path"] == "src/app/extra.py":
                assert len(calls["items"]) == 1
        extra.rename(root / "src/app/moved.py")
        assert api.code_search("calculate", answer="complete")["snapshot"] != both["snapshot"]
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


def test_a_typescript_call_at_file_level_is_a_stated_unlinked_call(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # #3171: Admission links a compiler target only between functions and methods, so the file call
    # stays open.
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="typescript"\nroots=["src"]\nnamespace="app"\ntsconfig="tsconfig.json"\n'
    )
    (root / "tsconfig.json").write_text('{"include":["src/**/*.ts"]}')
    (root / "src/regexes.ts").write_text(
        "function fixedBase64url(length: number): number {\n"
        "  return length;\n"
        "}\n"
        "export const md5 = fixedBase64url(22);\n"
        "export function use(): number {\n"
        "  return fixedBase64url(4);\n"
        "}\n"
    )
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("fixedBase64url", answer="complete")
        (item,) = [row for row in found["items"] if row["name"].endswith("fixedBase64url")]
        traced = api.call_paths(item["id"], found["snapshot"], depth=1)
        # The file call on line 4 is the only call without a link.
        assert "unlinked_calls" in traced["gaps"], traced
        assert "missing_caller" not in traced["gaps"], traced
        callers = [row["symbol"]["name"] for row in traced["items"] if row["calls"]]
        assert [name.split(".")[-1] for name in callers] == ["use"], traced


def test_typescript_calls_in_a_class_body_stay_open_and_the_reply_is_admitted(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # Admission links a compiler target only between functions and methods. A field initializer,
    # a decorator argument and a computed member name must not make it refuse the whole reply.
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="typescript"\nroots=["src"]\nnamespace="app"\ntsconfig="tsconfig.json"\n'
    )
    (root / "tsconfig.json").write_text('{"include":["src/**/*.ts"]}')
    (root / "src/k.ts").write_text(
        "function f(): string { return 'a'; }\n"
        "export function dec(_: string) { return (c: unknown) => c; }\n"
        "@dec(f())\n"
        "export class K {\n"
        "  i = f();\n"
        "  static s = f();\n"
        "  [f()]() { return 'b'; }\n"
        "}\n"
        "export function g(): string { return f(); }\n"
    )
    prepare_disposable_git(root)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("f", answer="complete")
        (item,) = [row for row in found["items"] if row["name"].split(".")[-1] == "f"]
        traced = api.call_paths(item["id"], found["snapshot"], depth=1)
        assert "unlinked_calls" in traced["gaps"], traced
        assert "missing_caller" not in traced["gaps"], traced
        callers = [row["symbol"]["name"] for row in traced["items"] if row["calls"]]
        assert [name.split(".")[-1] for name in callers] == ["g"], traced


def test_compiler_binding_requires_current_configuration(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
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
            lookup = api.code_search(text, scope="calls", answer="complete")
            assert lookup["coverage"]["source_candidates"] == 3
            assert lookup["coverage"]["statically_resolved_calls"] == 3
            assert lookup["coverage"]["unlinked_calls"] == 0
            (site,) = lookup["items"]
            assert site["resolution"] == "source_candidate", site
            assert site["reason"] and site["line"] and site["reference"]
        config.write_text('{"compilerOptions":{"importsNotUsedAsValues":"preserve"}}')
        with pytest.raises(CoreRefused, match="TS5023.*importsNotUsedAsValues"):
            api.code_search("invoke")
        config.write_text('{"extends":"./missing.json"}')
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
                await client.call_tool("code_search", {"text": "Base.run", "answer": "complete"})
            ).structured_content
            (seed,) = search["items"]
            query = {"symbol": seed["id"], "snapshot": search["snapshot"]}
            result = (await client.call_tool("call_paths", query)).structured_content
            tests = [row for row in result["items"] if row["symbol"]["is_test"]]
            # `Hook.__getattribute__` acts at run time only. The static link names `Base.run`.
            # `call_paths` yields rows in SITE-id SQL order without a specified name order (#3299).
            assert sorted(row["symbol"]["name"] for row in tests) == [
                "tests.test_logic.test_good",
                "tests.test_logic.test_hook",
            ]
            assert all(row["calls"][0]["binding"]["kind"] == "analyzer" for row in tests)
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
        calls = api.code_search("entry", scope="calls", answer="complete")
        assert {v["path"] for v in calls["items"]} == expected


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


def test_code_tools_do_not_compile_even_when_builds_are_allowed(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "src/lib.rs").write_text("pub fn entry() {}\n")
    (root / "Cargo.toml").write_text(
        '[package]\nname="app"\nversion="0.1.0"\nedition="2024"\n'
        '[dev-dependencies]\nno-such-crate = "99.0.0"\n'
    )
    prepare_disposable_git(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    cache = tmp_path / "compiler-cache"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("entry", answer="complete")
        (item,) = found["items"]
        traced = api.call_paths(item["id"], found["snapshot"])
        # Cargo rejects this manifest on check. Ordinary queries must never request that check.
        for reply in (found, traced):
            assert not any(
                "cargo check failed" in gap["reason"]
                for gap in reply["coverage"].get("collection_gaps", [])
            )
        assert not cache.exists()


def test_cargo_metadata_refusal_gives_unknown_gap_not_scan_refusal(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "src/lib.rs").write_text("pub fn entry() {}\n")
    (root / "Cargo.toml").write_text(
        '[package]\nname="app"\nversion="0.1.0"\nedition="2024"\n[dev_dependencies]\n'
    )
    (root / "archkeel.toml").write_text('[scan]\nlanguage="rust"\nnamespace="app"\nroots=["."]\n')
    prepare_disposable_git(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    use_worker_facts_cache(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("entry")
        gaps = found["coverage"]["collection_gaps"]
        assert gaps, found
        assert any(
            re.search(r"\(cargo \d+\.", g["reason"])
            and "failed to parse manifest" in g["reason"]
            and "dev_dependencies" in g["reason"]
            for g in gaps
        ), gaps


def test_code_index_hashes_inputs_at_publication_and_reuse(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    check_calls = 0
    real_exchange = identity.exchange

    def spy_exchange(binary: str, command: str, payload: bytes, **kwargs):
        nonlocal check_calls
        if command == "check-identity":
            check_calls += 1
        return real_exchange(binary, command, payload, **kwargs)

    monkeypatch.setattr(identity, "exchange", spy_exchange)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        first = api.code_search("calculate", answer="complete")
        # One check for each query, with and without a publication.
        assert check_calls == 1
        assert api.code_search("helper", answer="complete")["snapshot"] == first["snapshot"]
        assert check_calls == 2

        real_publish = identity.publish_rust_store

        def change_before_the_scan(*args, **kwargs):
            logic.write_text("def latest(): pass")
            return real_publish(*args, **kwargs)

        monkeypatch.setattr(identity, "publish_rust_store", change_before_the_scan)
        logic.write_text("def changed(): pass")
        with pytest.raises(CoreError, match="sources changed while publishing the code index"):
            api.search_code("changed")
