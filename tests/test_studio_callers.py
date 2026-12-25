# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio reads the callers of a function from the code index that MCP reads."""

import asyncio
import json
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode

import pytest
from explorer_support import browser
from mcp_support import client_for, wait_for_snapshot
from test_mcp_provisional_search import Gate, alive, release_build
from test_verdict_after_draft import _api, _call, _project, _studio

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

__all__ = ["release_build"]

SRC = Path(__file__).parents[1] / "src"
PROJECTS = {
    "python": {
        "pyproject.toml": '[project]\nname = "shop"\nversion = "1"\nrequires-python = ">=3.11"\n',
        "shop/__init__.py": "",
        "shop/price.py": "def total(n: int) -> int:\n    return n\n",
        "shop/cart.py": "from shop.price import total\n\n\n"
        "def pay() -> int:\n    return total(1)\n",
    },
    "rust": {
        "Cargo.toml": '[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2021"\n',
        "src/lib.rs": "pub fn total(n: u32) -> u32 {\n    n\n}\n"
        "pub fn pay() -> u32 {\n    total(1)\n}\n",
    },
    "typescript": {
        "package.json": '{"name": "shop"}\n',
        "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["src"]}\n',
        "src/price.ts": "export function total(n: number): number { return n; }\n",
        "src/cart.ts": 'import { total } from "./price.js";\n'
        "export function pay(): number { return total(1); }\n",
    },
}
MANY = PROJECTS["python"] | {
    "shop/cart.py": "from shop.price import total\n\n\n"
    + "\n\n".join(f"def pay{n}() -> int:\n    return total({n})\n" for n in range(60))
}


def _element(port: int, name: str) -> str:
    _, found = _api(port, "GET", "/api/v1/search?" + urlencode({"text": name, "limit": 20}))
    [item] = [
        i for i in found["items"] if i["kind"] == "function" and i["name"].endswith("." + name)
    ]
    return item["id"]


def _callers(port: int, element: str, **more: str) -> dict:
    """Ask until the index is ready, as the page does."""
    query = "/api/v1/callers?" + urlencode({"element": element, **more})
    end = time.monotonic() + 60
    while True:
        status, answer = _api(port, "GET", query)
        assert status == 200, answer
        if answer["index_state"] != "building":
            return answer
        assert "items" not in answer and time.monotonic() < end, answer
        time.sleep(0.05)


@pytest.mark.parametrize("language", PROJECTS)
@pytest.mark.usefixtures("release_core")
def test_studio_and_mcp_name_the_same_callers(tmp_path: Path, language: str) -> None:
    root = _project(tmp_path / "shop", PROJECTS[language])
    with _studio(root, tmp_path / "cache") as port:
        element = _element(port, "total")
        shown = _callers(port, element)
        assert shown["index_state"] == "complete" and shown["reason"] is None, shown
        assert shown["page_change"] is None
        [site] = shown["items"]
        assert site["caller_name"].endswith(".pay") and site["on_page"] is True, site
        assert "total(1)" in site["text"], site

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            found = await _call(client, "code_search", text="total", answer="complete")
            rows = await _call(
                client,
                "call_paths",
                symbol=element,
                snapshot=found["snapshot"],
                direction="in",
            )
            direct = [r["symbol"]["id"] for r in rows["items"] if r["role"] == "caller"]
            assert direct == [site["caller"]]
            assert found["snapshot"] == shown["index"], "one index for both"

    asyncio.run(drive())


@pytest.mark.usefixtures("release_core")
def test_a_changed_project_is_named_and_a_missing_id_is_no_empty_list(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    with _studio(root, tmp_path / "cache") as port:
        total, pay = _element(port, "total"), _element(port, "pay")
        none = _callers(port, pay)
        assert none["items"] == [] and none["total"] == 0 and none["reason"] is None
        assert none["gaps"], "an empty list names what the index does not prove"

        with (root / "shop/cart.py").open("a") as cart:
            cart.write("\n\ndef pay_twice() -> int:\n    return total(2)\n")
        newer = _callers(port, total)
        assert newer["page_change"], newer
        shown = {s["caller_name"]: s["on_page"] for s in newer["items"]}
        assert shown == {"shop.cart.pay": True, "shop.cart.pay_twice": False}

        (root / "shop/price.py").write_text("")
        gone = _callers(port, total)
        assert gone["reason"] == "not_indexed" and "items" not in gone and gone["page_change"]


@pytest.mark.usefixtures("release_core")
def test_pages_belong_to_one_index_and_two_tabs_do_not_mix(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", MANY)
    with _studio(root, tmp_path / "cache") as port:
        total = _element(port, "total")
        first = _callers(port, total)
        assert first["total"] == 60 and len(first["items"]) == 25

        def read_all(_tab: int) -> list[str]:
            page, lines = first, [s["relation"] for s in first["items"]]
            while page["next_cursor"]:
                page = _callers(port, total, cursor=page["next_cursor"])
                lines += [s["relation"] for s in page["items"]]
            return lines

        with ThreadPoolExecutor() as pool:
            tabs = list(pool.map(read_all, range(2)))
        assert tabs[0] == tabs[1] and len(set(tabs[0])) == 60

        with (root / "shop/cart.py").open("a") as cart:
            cart.write("# changed\n")
        _callers(port, total)
        path = "/api/v1/callers?" + urlencode({"element": total, "cursor": first["next_cursor"]})
        api = HTTPConnection("127.0.0.1", port, timeout=30)
        api.request("GET", path)
        reply = api.getresponse()
        assert reply.status == 400 and b"files changed" in reply.read()


@pytest.mark.usefixtures("release_core")
def test_the_route_takes_an_id_only_and_keeps_the_host_check(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    with _studio(root, tmp_path / "cache") as port:
        for query in ("", "element=", "element=x&path=shop/price.py", "element=x&text=total"):
            api = HTTPConnection("127.0.0.1", port, timeout=30)
            api.request("GET", f"/api/v1/callers?{query}")
            assert api.getresponse().status == 400, query
        api = HTTPConnection("127.0.0.1", port, timeout=30)
        api.request("GET", "/api/v1/callers?element=x", headers={"Host": "evil.example"})
        assert api.getresponse().status == 403


@pytest.mark.usefixtures("release_core")
def test_two_requests_share_one_build_and_closing_stops_it(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path, release_build: Gate
) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    page = tmp_path / "page.sqlite3"
    with ExitStack() as lease:
        tools = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert tools.index_state()["state"] is None, "opening Studio builds nothing"
        for _ in range(3):
            assert tools.callers("definition:x", page, "", False)["index_state"] == "building"
        end = time.monotonic() + 10
        while not release_build.held():
            assert time.monotonic() < end
            time.sleep(0.02)
        time.sleep(0.2)
        [pid] = release_build.held()
        assert alive(pid)
    assert not alive(pid)


@pytest.mark.usefixtures("release_core")
def test_a_failed_build_stays_failed_until_a_retry(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
) -> None:
    from archkeel.explorer.code import impact

    root = _project(tmp_path / "shop", PROJECTS["python"])
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    builds = []

    def broken(_self: object, _check: object) -> None:
        builds.append(1)
        raise OSError("disk full")

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", broken)
    with ExitStack() as lease:
        tools = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)

        def read(retry: bool) -> dict:
            end = time.monotonic() + 10
            answer = tools.callers("definition:x", tmp_path, "", retry)
            while answer["index_state"] == "building" and time.monotonic() < end:
                answer = tools.callers("definition:x", tmp_path, "", False)
            return answer

        for retry, count in ((False, 1), (False, 1), (True, 2)):
            answer = read(retry)
            assert answer["index_state"] == "failed" and "disk full" in answer["error"]
            assert len(builds) == count


@pytest.mark.usefixtures("release_core")
def test_a_finished_build_is_not_started_again(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        tools = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        # The state of the store in this check stays the one from before the build.
        check = tools.index.check()
        assert tools.index.first.start(check, False)["state"] == "building"
        tools.index.first.settle()
        assert tools.index.first.start(check, False)["state"] == "complete"


# Studio in its own process, with a build that waits in a core process until it is stopped.
HELD_STUDIO = """
import sys
from archkeel.cli import main
from archkeel.exchange import native_scan
from archkeel.explorer.code import impact
hold = sys.argv.pop(1)
impact._CodeAnalysis._publish_ahead = lambda *_: native_scan.exchange(hold, "scan", b"{}")
sys.exit(main())
"""


@pytest.mark.usefixtures("release_core")
def test_ending_studio_stops_the_build_that_it_started(tmp_path: Path, release_build: Gate) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"])
    studio = subprocess.Popen(
        [sys.executable, "-c", HELD_STUDIO, str(tmp_path / "held-core"), "studio"]
        + ["--root", str(root), "--no-open", "--port", "0", "--json"],
        env={**os.environ, "PYTHONPATH": str(SRC), "XDG_CACHE_HOME": str(tmp_path / "cache")},
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        assert studio.stdout is not None
        port = int(json.loads(studio.stdout.readline())["url"].rstrip("/").rsplit(":", 1)[1])
        path = "/api/v1/callers?" + urlencode({"element": _element(port, "total")})
        assert _api(port, "GET", path)[1]["index_state"] == "building"
        end = time.monotonic() + 10
        while not release_build.held():
            assert time.monotonic() < end
            time.sleep(0.02)
        [pid] = release_build.held()
        assert alive(pid)
        studio.terminate()
        studio.wait(timeout=10)
        assert not alive(pid)
    finally:
        release_build.set()
        studio.kill()
        studio.wait(timeout=10)


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_one_click_shows_the_callers_when_the_index_is_ready(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["rust"])
    with _studio(root, tmp_path / "cache") as port, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        page.evaluate(
            "(() => { document.getElementById('search').value = 'total';"
            " document.getElementById('search-form').requestSubmit(); })()"
        )
        row = "document.querySelector('.studio-search-results li button')"
        page.wait(f"{row} !== null", 20)
        page.evaluate(f"{row}.click()")
        callers = "document.querySelector('.inspector-callers')"
        page.wait(f"{callers} !== null", 20)
        page.evaluate(f"{callers}.querySelector('summary').click()")
        page.wait(f"{callers}.innerText.includes('shop.pay')", 60)
        text = page.evaluate(f"{callers}.innerText")
        assert "1 call site)" in text and "src/lib.rs:5" in text and "total(1)" in text, text
        page.evaluate(
            f"[...{callers}.querySelectorAll('button')]"
            ".find(b => b.innerText.startsWith('Select')).click()"
        )
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'pay'", 20)
