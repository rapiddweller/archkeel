# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
# SPDX-License-Identifier: MIT
"""Opt-in source-only MCP acceptance on the pinned HTTPX releases."""

import ast
import asyncio
import os
import shutil
import subprocess
from collections.abc import Iterator
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest
from mcp_support import client_for

from tools.fixture_source import checkout

if TYPE_CHECKING:
    from fastmcp import Client

_HEAD = "26d48e0634e6ee9cdc0533996db289ce4b430177"
_BASE = "80960fa31918d7663c3f4c3ad61661cf0e80628f"
_REMOTE = "https://github.com/encode/httpx.git"
_CONFIG = '[scan]\nlanguage="python"\nroots=["."]\nnamespace=""\npython="3.11"\n'
_TLS = "httpx._config.create_ssl_context"
_ORIGIN = "httpx._client._same_origin"
_REDIRECT = "httpx._client.BaseClient._redirect_headers"
_RESPONSES = "tests/models/test_responses.py"
_STREAM = "tests.models.test_responses.streaming_body"
_AFTER_FRESHNESS_TTL = 2.05
_FUNCTION = (ast.FunctionDef, ast.AsyncFunctionDef)
Row = dict[str, Any]

pytestmark = pytest.mark.skipif(
    os.environ.get("ARCHKEEL_TEST_HTTPX") != "1", reason="run make test-mcp-httpx"
)


def _git(root: Path, *args: str) -> str:
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    return subprocess.run(
        [
            "git",
            "--no-replace-objects",
            "-c",
            f"core.hooksPath={os.devnull}",
            "-c",
            "user.name=ArchKeel Test",
            "-c",
            "user.email=archkeel@example.invalid",
            "-C",
            str(root),
            *args,
        ],
        env=env,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    ).stdout.strip()


def _commit(root: Path, name: str) -> str:
    _git(root, "commit", "-qm", name)
    return _git(root, "rev-parse", "HEAD")


def _overlay(root: Path, commit: str) -> str:
    _git(root, "checkout", "-q", "--detach", commit)
    (root / "archkeel.toml").write_text(_CONFIG, encoding="utf-8")
    _git(root, "add", "-f", "archkeel.toml")
    revision = _commit(root, "Add ArchKeel scan configuration")
    assert _git(root, "diff", "--name-only", commit, revision) == "archkeel.toml"
    return revision


def _repository(tmp_path: Path) -> tuple[Path, str, str]:
    source = os.environ.get("ARCHKEEL_HTTPX_SOURCE")
    remote = Path(source).resolve(strict=True).as_uri() if source else _REMOTE
    root = tmp_path / "source"
    with (
        checkout({"repo": remote, "commit": _HEAD}) as head,
        checkout({"repo": remote, "commit": _BASE}) as base,
    ):
        shutil.copytree(head, root, symlinks=True)
        _git(root, "fetch", "-q", "--update-shallow", str(base), _BASE)
    return root, _overlay(root, _BASE), _overlay(root, _HEAD)


def _defs(root: Path, path: str) -> list[ast.stmt]:
    return ast.parse((root / path).read_bytes(), filename=path).body


def _tests(
    nodes: list[ast.stmt], module: str
) -> Iterator[tuple[str, ast.FunctionDef | ast.AsyncFunctionDef]]:
    for item in nodes:
        if isinstance(item, _FUNCTION) and item.name.startswith("test_"):
            yield f"{module}.{item.name}", item
        elif isinstance(item, ast.ClassDef) and item.name.startswith("Test"):
            for member in item.body:
                if isinstance(member, _FUNCTION) and member.name.startswith("test_"):
                    yield f"{module}.{item.name}.{member.name}", member


def _inventory(root: Path) -> set[str]:
    expected = set()
    for file in sorted((root / "tests").rglob("*.py")):
        if not (file.name.startswith("test_") or file.name.endswith("_test.py")):
            continue
        path = file.relative_to(root)
        for name, _ in _tests(_defs(root, path.as_posix()), ".".join(path.with_suffix("").parts)):
            expected.add(name)
    assert len(expected) == 539
    return expected


def _calls(root: Path, file: str, callee: str) -> list[tuple[str, int]]:
    return sorted(
        (name, expr.lineno)
        for name, fn in _tests(_defs(root, file), ".".join(Path(file).with_suffix("").parts))
        for expr in ast.walk(fn)
        if isinstance(expr, ast.Call) and ast.unparse(expr.func) == callee
    )


async def _mcp(client: "Client", tool: str, **args: object) -> Row:
    response = await client.call_tool(tool, args)
    assert response.structured_content is not None, response
    return response.structured_content


async def _pages(client: "Client", tool: str, **args: object) -> tuple[Row, list[Row]]:
    first = await _mcp(client, tool, limit=100, **args)
    assert not first.get("truncated"), first
    rows = list(first["items"])
    cursor = first["next_cursor"]
    while cursor:
        page = await _mcp(client, tool, limit=100, cursor=cursor, **args)
        assert page["analysis"] == first["analysis"]
        rows.extend(page["items"])
        cursor = page["next_cursor"]
    assert len(rows) == first["total_returned_by_scan"]
    return first, rows


async def _trace(client: "Client", name: str) -> tuple[Row, Row, list[Row]]:
    search = await _mcp(client, "code_search", text=name, wait=True)
    (hit,) = [row for row in search["items"] if row["name"] == name]
    _, rows = await _pages(client, "call_paths", symbol=hit["id"], snapshot=search["snapshot"])
    return search, hit, rows


def _routes(
    rows: list[Row], name: str, file: str, targets: tuple[str, ...]
) -> list[tuple[str, int]]:
    matched = []
    for row in rows:
        symbol = row["symbol"]
        if not symbol.get("is_test") or symbol["location"]["path"] != file:
            continue
        if tuple(step["callee_name"] for step in row["calls"]) != targets + (name,):
            continue
        first = row["calls"][0]
        call = first["locations"][0]
        assert call["path"] == file and call["line"] > symbol["location"]["line"]
        if name in (_TLS, _ORIGIN):
            assert first["resolution"] == "source_candidate"
            assert first["binding"] == {
                "kind": "analyzer",
                "producer": "ty 650cd513d4cb3f50c2694b68a895e2a5e86854f1",
            }
            _, declaration = first["locations"]
            assert (declaration["path"], declaration["line"]) == (
                ("httpx/_config.py", 23) if name == _TLS else ("httpx/_client.py", 546)
            )
        matched.append((symbol["name"], call["line"]))
    return sorted(matched)


async def _tls(client: "Client", root: Path, base: str) -> None:
    expected = _calls(root, "tests/test_config.py", "httpx.create_ssl_context")
    assert len({name for name, _ in expected}) == len(expected) == 11
    _, sites = await _pages(
        client,
        "code_search",
        text="create_ssl_context",
        scope="calls",
        file="tests/test_config.py",
        wait=True,
    )
    assert len(sites) == len(expected)
    assert {site["line"] for site in sites} == {line for _, line in expected}
    _, _, rows = await _trace(client, _TLS)
    assert _routes(rows, _TLS, "tests/test_config.py", ()) == expected
    assert not any(row["symbol"]["name"].endswith(".test_limits_eq") for row in rows)
    first, impact = await _pages(
        client,
        "change_impact",
        mode="version",
        commit=base,
        changed_file="httpx/_config.py",
        tests_only=True,
    )
    assert first["before"]["revision"] == base
    assert first["files"] == 1
    for side in ("before", "after"):
        assert (
            _routes(
                [row for row in impact if row.get("side") == side], _TLS, "tests/test_config.py", ()
            )
            == expected
        )


async def _redirect(client: "Client", root: Path) -> None:
    expected = _calls(root, "tests/client/test_headers.py", "client._redirect_headers")
    assert len({name for name, _ in expected}) == len(expected) == 5
    _, _, rows = await _trace(client, _ORIGIN)
    assert _routes(rows, _ORIGIN, "tests/client/test_headers.py", (_REDIRECT,)) == expected
    assert not any(row["symbol"]["name"].endswith(".test_request_auto_headers") for row in rows)


async def _stream_diff(client: "Client", expected: set[str], **comparison: object) -> None:
    result, rows = await _pages(
        client, "change_impact", changed_file=_RESPONSES, tests_only=True, **comparison
    )
    assert result["files"] == 1
    if "commit" in comparison:
        assert result["before"]["revision"] == comparison["commit"]
    for side in ("before", "after"):
        selected = [row for row in rows if row["side"] == side]
        assert result[side]["affected_tests"] == len(selected) == len(expected)
        assert {name for name, _ in _routes(selected, _STREAM, _RESPONSES, ())} == expected


async def _stream(client: "Client", root: Path, head: str) -> None:
    calls = _calls(root, _RESPONSES, "streaming_body")
    expected = {name for name, _ in calls}
    assert len(expected) == 9
    search, hit, rows = await _trace(client, _STREAM)
    assert _routes(rows, _STREAM, _RESPONSES, ()) == calls
    assert {row["symbol"]["name"] for row in rows if row["symbol"]["is_test"]} == expected

    source = {"snapshot": search["snapshot"], "reference": hit["reference"]}
    excerpt = await _mcp(client, "code_source", **source)
    assert excerpt["path"] == _RESPONSES
    path = root / _RESPONSES
    original = path.read_bytes()
    marker = b"def streaming_body() -> typing.Iterator[bytes]:\n"
    assert original.count(marker) == 1
    try:
        block = marker + b'    yield b"Hello, "\n    yield b"world!"\n'
        assert original.count(block) == 1
        replaced = original.replace(block, block.replace(b"world!", b"world?"))
        path.write_bytes(replaced)
        await asyncio.sleep(_AFTER_FRESHNESS_TTL)
        await _stream_diff(client, expected)
        path.write_bytes(original.replace(marker, marker + b'    yield b""\n'))
        await asyncio.sleep(_AFTER_FRESHNESS_TTL)
        inserted = await _mcp(client, "code_search", text=_STREAM, wait=True)
        assert inserted["snapshot"] != search["snapshot"]
        assert inserted["items"] == [dict(hit, end_line=hit["end_line"] + 1)]
        assert (await client.call_tool("code_source", source, raise_on_error=False)).is_error
        await _stream_diff(client, expected)
        _git(root, "add", _RESPONSES)
        inserted_commit = _commit(root, "Insert streaming body line for analysis")
        _git(root, "checkout", "-q", "--detach", head)
    finally:
        if path.read_bytes() != original:
            path.write_bytes(original)
    await asyncio.sleep(_AFTER_FRESHNESS_TTL)
    refreshed = await _mcp(client, "code_search", text=_STREAM, wait=True)
    assert refreshed["snapshot"] != inserted["snapshot"]
    assert refreshed["items"] == search["items"]
    current = await _mcp(client, "code_search", text=_STREAM, wait=True)
    assert current["snapshot"] == refreshed["snapshot"]
    restored = await _mcp(
        client, "code_source", snapshot=current["snapshot"], reference=hit["reference"]
    )
    assert restored["lines"] == excerpt["lines"]
    await _stream_diff(client, expected, mode="version", commit=inserted_commit)


def test_httpx_source_acceptance(tmp_path: Path, release_core: Path) -> None:
    root, base, head = _repository(tmp_path)
    assert release_core.is_file()
    expect_inventory = _inventory(root)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--code") as client:
            info = await _mcp(client, "session_info", expected_root=str(root))
            assert info["worktree_match"] is True
            response, rows = await _pages(client, "code_search", text="", scope="tests")
            assert all(row["is_test"] for row in rows)
            tests = rows
            assert response["coverage"]["test_definitions"] == 539
            assert len(tests) == 539
            assert {row["name"] for row in tests} == expect_inventory
            assert len({row["id"] for row in tests if row["id"]}) == len(tests)
            assert not any(row["name"].split(".")[-1] == "test_helper" for row in tests)
            await _tls(client, root, base)
            await _redirect(client, root)
            await _stream(client, root, head)
            config = root / "archkeel.toml"
            try:
                config.write_text(
                    '[scan]\nlanguage="python"\nroots=["httpx"]\nnamespace="httpx"\npython="3.11"\n'
                )
                await asyncio.sleep(_AFTER_FRESHNESS_TTL)
                package, scoped = await _pages(client, "code_search", text="", scope="tests")
                assert {row["name"] for row in scoped} == expect_inventory
                assert package["coverage"]["test_definitions"] == len(scoped)
                await _redirect(client, root)
            finally:
                config.write_text(_CONFIG, encoding="utf-8")

    asyncio.run(drive())
    assert _git(root, "status", "--porcelain", "--untracked-files=all") == ""
    assert _git(root, "diff", "--name-only", _HEAD) == "archkeel.toml"
