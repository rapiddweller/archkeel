# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An open session verifies a contract as soon as a draft exists (AD-3997)."""

import asyncio
import json
import os
import subprocess
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path

import pytest
from explorer_support import browser
from mcp_support import client_for, wait_for_snapshot

from archkeel.exchange.core_contract import contract_state
from archkeel.git.repository import prepare_disposable_git

ROOT = Path(__file__).resolve().parents[1]
DRAFT = {"schema": "archkeel-contract-6", "id": "shop", "responsibilities": ["Sell."]}
INIT = {"op": "init_contract", "id": "shop", "responsibilities": ["Sell."]}
UNCOMMITTED = "Contract: uncommitted draft, not authorized"
NOT_CHECKED = "Contract: authorization not checked"
PROJECTS = {
    "python": {
        "pyproject.toml": '[project]\nname = "shop"\nversion = "1"\nrequires-python = ">=3.11"\n',
        "shop/__init__.py": "",
        "shop/cart.py": "def total() -> int:\n    return 1\n",
    },
    "typescript": {
        "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "files": ["cart.ts"]}\n',
        "cart.ts": "export const total = 1;\n",
    },
}


def _project(root: Path, files: dict[str, str]) -> Path:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    prepare_disposable_git(root)
    return root


def _container(root: Path) -> Path:
    """Two projects below a root contract that only excludes a folder."""
    root_contract = DRAFT | {"scan": {"exclude": ["docs"]}}
    return _project(
        root,
        {
            ".archkeel.json": json.dumps(root_contract),
            **{f"py/{name}": text for name, text in PROJECTS["python"].items()},
            **{f"ts/{name}": text for name, text in PROJECTS["typescript"].items()},
        },
    )


async def _call(client, tool: str, **arguments: object) -> dict:
    return (await client.call_tool(tool, arguments)).structured_content


@pytest.mark.parametrize("language", PROJECTS)
@pytest.mark.usefixtures("release_core")
def test_mcp_goes_from_the_open_project_to_a_verdict(tmp_path: Path, language: str) -> None:
    root = _project(tmp_path / "shop", PROJECTS[language])

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            info = await wait_for_snapshot(client, root)
            assert info["session_mode"] == "discovery"
            assert "No contract exists" in info["no_verdict_reason"]
            verdict = await _call(client, "verdict")
            assert verdict["status"] is None and "then rescan" in verdict["reason"]

            # A refused contract is no missing contract.
            (root / ".archkeel.json").write_text("{")
            assert (await _call(client, "rescan"))["outcome"] in {"refused", "failed"}
            refused = await _call(client, "verdict")
            assert refused["status"] is None and "was refused" in refused["reason"], refused
            assert "No contract exists" not in refused["reason"]
            assert ".archkeel.json" in refused["reason"]
            (root / ".archkeel.json").unlink()

            edit = await _call(client, "contract_edit", expected_revision="none", edit=INIT)
            assert edit["outcome"] == "applied", edit
            first = await _call(client, "rescan")
            assert first["outcome"] == "completed" and first["kind"] == "current", first
            assert first["status"] in {"PASS", "UNKNOWN"} and "reason" not in first
            assert first["contract_state"] == UNCOMMITTED
            info = await _call(client, "session_info")
            assert info["session_mode"] == "live_part" and info["no_verdict_reason"] is None
            assert (await _call(client, "verdict"))["contract_state"] == UNCOMMITTED
            page = await _call(client, "verification")
            assert page["contract_state"] == UNCOMMITTED
            assert (await _call(client, "comparison"))["status"]

            # Another tool changes the contract file.
            (root / ".archkeel.json").write_text(json.dumps(DRAFT | {"id": "shop-two"}))
            second = await _call(client, "rescan")
            assert second["contract_revision"] != first["contract_revision"]

            # A broken contract shows its error. The session keeps the last good snapshot.
            for broken in ("{", json.dumps(DRAFT | {"invented": 1})):
                (root / ".archkeel.json").write_text(broken)
                refused = await _call(client, "rescan")
                assert refused["outcome"] in {"refused", "failed"}, refused
                assert refused["snapshot"] == second["snapshot"] and refused["message"]
                assert (await _call(client, "session_info"))["session_mode"] == "live_part"

            (root / ".archkeel.json").unlink()
            back = await _call(client, "rescan")
            assert back["status"] is None and "No contract exists" in back["reason"]

        (root / ".archkeel.json").write_text(json.dumps(DRAFT))
        async with client_for(root, tmp_path / "cache") as client:
            info = await wait_for_snapshot(client, root)
            assert info["session_mode"] == "live_part"

    asyncio.run(drive())


@pytest.mark.usefixtures("release_core")
def test_mcp_opens_discovery_beside_a_contract_only_without_a_single_project(
    tmp_path: Path,
) -> None:
    root = _container(tmp_path / "container")

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            info = await wait_for_snapshot(client, root)
            assert info["session_mode"] == "discovery"
            assert "no deterministic single-language project" in info["no_verdict_reason"]
            assert "--system" in (await _call(client, "verdict"))["reason"]
        (root / ".archkeel.json").write_text("{")
        async with client_for(root, tmp_path / "cache") as client:
            async with asyncio.timeout(60):
                while (info := await _call(client, "session_info"))["scan_state"] == "pending":
                    await asyncio.sleep(0.1)
            assert info["scan_state"] == "failed" and ".archkeel.json" in info["message"], info
            # The first scan met a broken contract. The same session reads the corrected one.
            again = await client.call_tool("rescan", {}, raise_on_error=False)
            assert again.is_error and ".archkeel.json" in again.content[0].text
            assert "call rescan again" in again.content[0].text
            (root / ".archkeel.json").write_text(json.dumps(DRAFT))
            assert (await _call(client, "rescan"))["outcome"] == "completed"
            info = await _call(client, "session_info")
            assert info["scan_state"] == "ready" and info["session_mode"] == "discovery"
        (root / ".archkeel.json").write_text(json.dumps(DRAFT))
        async with client_for(root, tmp_path / "cache", "--discovery") as client:
            info = await wait_for_snapshot(client, root)
            assert "without --discovery" in info["no_verdict_reason"]
            tools = {tool.name for tool in await client.list_tools()}
            assert not tools & {"comparison", "collect_compiler_facts"}

    asyncio.run(drive())


MIXED = PROJECTS["python"] | PROJECTS["typescript"]
CHILD = {
    "schema": "archkeel-contract-6",
    "id": "cart",
    "responsibilities": ["Own the cart."],
    "scan": {"language": "python", "roots": ["cart"], "namespace": "cart"},
}
SEVERAL = {
    "two languages": (MIXED, DRAFT, "ambiguous project layout"),
    "two languages and scan.exclude": (
        MIXED,
        DRAFT | {"scan": {"exclude": ["docs"]}},
        "ambiguous project layout",
    ),
    "a child part inside the root project": (
        PROJECTS["python"]
        | {"cart/__init__.py": "", "cart/.archkeel.json": json.dumps(CHILD), "shop/other.py": ""},
        DRAFT,
        "partially overlaps",
    ),
}


@pytest.mark.parametrize("case", SEVERAL)
@pytest.mark.usefixtures("release_core")
def test_a_root_that_names_no_single_project_still_opens_with_the_reason(
    tmp_path: Path, case: str
) -> None:
    files, contract, reason = SEVERAL[case]
    root = _project(tmp_path / "shop", files | {".archkeel.json": json.dumps(contract)})

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            info = await wait_for_snapshot(client, root)
            assert info["session_mode"] == "discovery"
            assert reason in info["no_verdict_reason"], info
            assert (await _call(client, "verdict"))["status"] is None

    asyncio.run(drive())


@contextmanager
def _studio(root: Path, cache: Path) -> Iterator[int]:
    env = {**os.environ, "PYTHONPATH": str(ROOT / "src"), "XDG_CACHE_HOME": str(cache)}
    process = subprocess.Popen(
        [sys.executable, "-m", "archkeel.cli", "studio", "--root", str(root)]
        + ["--no-open", "--port", "0", "--json"],
        env=env,
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        assert process.stdout is not None
        answer = json.loads(process.stdout.readline())
        assert "url" in answer, answer
        yield int(answer["url"].rstrip("/").rsplit(":", 1)[1])
    finally:
        process.terminate()
        process.wait(timeout=10)


def _api(port: int, method: str, path: str, body: object = None) -> tuple[int, dict]:
    api = HTTPConnection("127.0.0.1", port, timeout=60)
    headers = {"Origin": f"http://127.0.0.1:{port}"} if method == "POST" else {}
    if body is not None:
        headers["Content-Type"] = "application/json"
    api.request(method, path, json.dumps(body) if body is not None else None, headers)
    reply = api.getresponse()
    status, answer = reply.status, json.loads(reply.read())
    api.close()
    return status, answer


@pytest.mark.parametrize("language", PROJECTS)
@pytest.mark.usefixtures("release_core", "studio_assets")
def test_studio_goes_from_the_open_project_to_a_verdict(tmp_path: Path, language: str) -> None:
    root = _project(tmp_path / "shop", PROJECTS[language])
    with _studio(root, tmp_path / "cache") as port, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        text = "document.querySelector('#{}')?.innerText"
        page.wait(f"{text.format('no-verdict')}?.includes('No contract exists')", 20)
        (root / ".archkeel.json").write_text("{")
        page.evaluate("document.querySelector('#studio-rescan-project').click()")
        page.wait(f"{text.format('no-verdict')}?.includes('was refused')", 30)
        assert "No contract exists" not in page.evaluate(text.format("no-verdict"))
        (root / ".archkeel.json").unlink()

        status, edit = _api(
            port, "POST", "/api/v1/contract/edit", {"expected_revision": "none", "edit": INIT}
        )
        assert status == 200 and edit["outcome"] == "applied", edit
        page.evaluate("document.querySelector('#studio-rescan-project').click()")
        page.wait(f"{text.format('contract-state')} === '{UNCOMMITTED}'", 30)
        shown = page.evaluate("document.querySelector('.studio-verdict-badge').innerText").strip()
        assert shown in {"PASS", "UNKNOWN"}
        assert page.evaluate("document.querySelector('#no-verdict') === null")

        (root / ".archkeel.json").write_text("{")
        status, failed = _api(port, "POST", "/api/v1/contract/rescan")
        assert status == 422 and ".archkeel.json" in failed["error"]
        assert _api(port, "GET", "/api/v1/verification")[1]["kind"] == "historical"


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_studio_says_why_a_repository_with_two_projects_has_no_verdict(tmp_path: Path) -> None:
    root = _container(tmp_path / "container")
    with _studio(root, tmp_path / "cache") as port:
        overview = _api(port, "GET", "/api/v1/overview")[1]
        assert overview["artifact"]["kind"] == "discovery"
        assert "no deterministic single-language project" in overview["no_verdict_reason"]


def test_the_contract_state_names_only_what_git_proves(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    files = [".archkeel.json", "new/part/.archkeel.json"]
    assert contract_state(root, files) == NOT_CHECKED
    (root / "shop/cart.py").write_text("changed = 1\n")
    assert contract_state(root, files) == NOT_CHECKED
    (root / "new/part").mkdir(parents=True)
    (root / "new/part/.archkeel.json").write_text("{}")
    assert contract_state(root, files) == UNCOMMITTED
    assert contract_state(root, files, current=False) == NOT_CHECKED
    committed = _project(tmp_path / "done", {".archkeel.json": json.dumps(DRAFT)})
    assert contract_state(committed, files[:1]) == NOT_CHECKED
    assert contract_state(tmp_path / "no-repository", files) == NOT_CHECKED


def test_a_contract_that_git_ignores_is_an_uncommitted_draft(tmp_path: Path) -> None:
    ignore = {".gitignore": "local/\n/.archkeel.json\n"}
    root = _project(tmp_path / "shop", PROJECTS["python"] | {"shop/part.py": ""})
    (root / ".gitignore").write_text(ignore[".gitignore"])
    (root / "local/copy").mkdir(parents=True)
    (root / "local/copy/.archkeel.json").write_text("{}")
    # The scan read no contract in the ignored folder, so a copy there says nothing.
    assert contract_state(root, []) == NOT_CHECKED
    (root / ".archkeel.json").write_text(json.dumps(DRAFT))
    assert contract_state(root, [".archkeel.json"]) == UNCOMMITTED
    assert contract_state(root, ["local/copy/.archkeel.json"]) == UNCOMMITTED
