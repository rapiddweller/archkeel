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
from archkeel.explorer.http.callers import callers_response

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
    "java": {
        "pom.xml": "<project/>\n",
        "src/main/java/shop/price/Aa.java": "package shop.price;\n\npublic class Aa {\n"
        "    public static int total(int n) { return n; }\n}\n",
        "src/main/java/shop/Cart.java": "package shop;\n\nimport shop.price.Aa;\n\n"
        "public class Cart {\n    public int pay() { return Aa.total(1); }\n}\n",
    },
}
#: A second part whose scan fails: its configuration extends a file that does not exist.
BROKEN_WEB = {
    "web/package.json": '{"name": "web"}\n',
    "web/tsconfig.json": '{"extends": "./absent.json", "include": ["src"]}\n',
    "web/src/cart.ts": "export function pay(): number { return 1; }\n",
}
MANY = PROJECTS["python"] | {
    "shop/cart.py": "from shop.price import total\n\n\n"
    + "\n\n".join(f"def pay{n}() -> int:\n    return total({n})\n" for n in range(60))
}


def _element(port: int, name: str) -> str:
    _, found = _api(port, "GET", "/api/v1/search?" + urlencode({"text": name, "limit": 20}))
    [item] = [
        i
        for i in found["items"]
        if i["kind"] in ("function", "method") and i["name"].endswith("." + name)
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
def test_each_answer_names_the_part_whose_scan_failed(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"] | BROKEN_WEB)
    with _studio(root, tmp_path / "cache") as port:
        element = _element(port, "total")
        shown = _callers(port, element)
        first = shown["limitations"][0]
        assert "web/tsconfig.json" in first["reason"] and first["part"], shown
        assert shown["limitations_total"] >= 1
        assert "partial_or_unknown_call_coverage" in shown["gaps"]

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            found = await _call(client, "code_search", text="total", answer="complete")
            calls = await _call(client, "code_search", text="pay", scope="calls", answer="complete")
            known = {"symbol": element, "snapshot": found["snapshot"]}
            callers = await _call(client, "call_paths", **known, direction="in")
            callees = await _call(client, "call_paths", **known, direction="out")
            query = "MATCH (a)-[:CALLS]->(b) RETURN a.name LIMIT 1"
            graph = await _call(client, "query_graph", query=query)
            files = await _call(client, "check_index_coverage", scopes=["web"])
            impact = await _call(client, "change_impact")
            answers = [found, calls, callers, callees, graph, files]
            for answer in (*answers, impact["before"], impact["after"]):
                assert answer["coverage"]["call_coverage_limitations"][0] == first, answer
                assert "partial_or_unknown_call_coverage" in answer["gaps"]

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


@pytest.mark.parametrize(
    "path, old, new",
    [
        ("src/main/java/shop/price/Aa.java", " total(", " tatol("),
        ("src/main/java/shop/price/Aa.java", "class Aa ", "class Zz "),
    ],
    ids=["other-name", "other-owner"],
)
@pytest.mark.usefixtures("release_core")
def test_an_id_that_now_names_another_definition_has_no_callers(
    tmp_path: Path, path: str, old: str, new: str
) -> None:
    """A Java ID holds the path and the offset, so an edit in place can keep it."""
    files = PROJECTS["java"] | {
        path: "package shop.price;\n\npublic class Aa {\n"
        "    public static int total(int n) { return n; }\n"
        "    public static int twice(int n) { return total(n); }\n}\n"
    }
    root = _project(tmp_path / "shop", files)
    with _studio(root, tmp_path / "cache") as port:
        total, twice = _element(port, "total"), _element(port, "twice")
        assert twice in [s["caller"] for s in _callers(port, total)["items"]]
        source = (root / path).read_text()
        (root / path).write_text(
            source.replace(old, new).replace(
                "return total(", f"return{new if '(' in new else ' total('}"
            )
        )
        answer = _callers(port, total)
        assert answer["reason"] == "not_indexed" and "items" not in answer, answer
        assert answer["page_change"]


@pytest.mark.usefixtures("release_core")
def test_a_caller_that_changed_its_name_is_not_on_the_page(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["java"])
    with _studio(root, tmp_path / "cache") as port:
        total = _element(port, "total")
        cart = root / "src/main/java/shop/Cart.java"
        cart.write_text(cart.read_text().replace(" pay(", " yap("))
        [site] = _callers(port, total)["items"]
        assert site["caller_name"].endswith(".yap") and site["on_page"] is False, site


@pytest.mark.usefixtures("release_core")
def test_a_long_possible_caller_is_cut_and_says_so(tmp_path: Path) -> None:
    chain = "x" + ".next()" * 60 + ".total(1)"
    long = {"shop/long.py": f"def far(x):\n    return {chain}\n\n\ndef near(x):\n    x.total(2)\n"}
    root = _project(tmp_path / "shop", PROJECTS["python"] | long)
    with _studio(root, tmp_path / "cache") as port:
        found = _callers(port, _element(port, "total"))["unlinked"]["items"]
        cut = {call["expression_cut"]: len(call["expression"]) for call in found}
        assert cut == {True: 320, False: len("x.total")}, found


@pytest.mark.usefixtures("release_core")
def test_a_caller_with_its_own_caller_leaves_the_list_complete(tmp_path: Path) -> None:
    more = {"shop/main.py": "from shop.cart import pay\n\n\ndef run() -> int:\n    return pay()\n"}
    root = _project(tmp_path / "shop", PROJECTS["python"] | more)
    with _studio(root, tmp_path / "cache") as port:
        shown = _callers(port, _element(port, "total"))
        assert shown["total"] == 1 and "depth_limit" not in shown["gaps"], shown
        assert "no_test_definitions_observed" in shown["gaps"], "a true gap stays"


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
        for query in (
            "",
            "element=",
            "element=x&path=shop/price.py",
            "element=x&text=total",
            "element=x&limit=0",
            "element=x&limit=251",
            "element=x&limit=2.5",
            "element=x&limit=-1",
            "element=x&limit=0001",
            "element=x&limit=abc",
        ):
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


@pytest.mark.parametrize(
    "arguments, retry", [({}, False), ({"retry": "0"}, False), ({"retry": "1"}, True)]
)
def test_only_retry_1_is_a_retry(tmp_path: Path, arguments: dict[str, object], retry: bool) -> None:
    asked = []

    def read(
        _element: str,
        _page: Path,
        _cursor: str,
        again: bool,
        _direction: str = "in",
        _limit: int | None = None,
    ) -> dict[str, object]:
        asked.append(again)
        return {}

    callers_response(read, None, tmp_path, {"element": "x"} | arguments)
    assert asked == [retry]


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


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_the_page_names_the_part_whose_scan_failed(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", PROJECTS["python"] | BROKEN_WEB)
    with _studio(root, tmp_path / "cache") as port, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        page.evaluate(
            "(() => { document.getElementById('search').value = 'shop.price.total';"
            " document.getElementById('search-form').requestSubmit(); })()"
        )
        row = "document.querySelector('.studio-search-results li button')"
        page.wait(f"{row} !== null", 20)
        page.evaluate(f"{row}.click()")
        callers = "document.querySelector('.inspector-callers')"
        page.wait(f"{callers} !== null", 20)
        page.evaluate(f"{callers}.querySelector('summary').click()")
        page.wait(f"{callers}.innerText.includes('Callers can be missing')", 60)
        text = page.evaluate(f"{callers}.innerText")
        assert "web/tsconfig.json" in text and "shop.cart.pay" in text, text


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_show_more_keeps_the_focus_and_a_stopped_search_says_so(tmp_path: Path) -> None:
    # `totals` holds the name `total`, but it is another name: 1000 hits and no possible caller.
    noise = "def noise(totals):\n" + "    totals(1)\n" * 1001
    root = _project(tmp_path / "shop", MANY | {"shop/noise.py": noise})
    with _studio(root, tmp_path / "cache") as port, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        page.evaluate(
            "(() => { document.getElementById('search').value = 'shop.price.total';"
            " document.getElementById('search-form').requestSubmit(); })()"
        )
        row = "document.querySelector('.studio-search-results li button')"
        page.wait(f"{row} !== null", 20)
        page.evaluate(f"{row}.click()")
        callers = "document.querySelector('.inspector-callers')"
        page.wait(f"{callers} !== null", 20)
        page.evaluate(f"{callers}.querySelector('summary').click()")
        sites = f"[...{callers}.querySelectorAll('.inspector-relation')]"
        page.wait(f"{sites}.length === 25", 60)
        assert "The search stopped at its limit" in page.evaluate(f"{callers}.textContent")
        page.evaluate(
            f"(() => {{ const more = [...{callers}.querySelectorAll('button')]"
            ".find(b => b.innerText === 'Show more'); more.focus(); more.click(); })()"
        )
        page.wait(f"{sites}.length === 50", 20)
        page.wait(f"{sites}.indexOf(document.activeElement) === 25", 5)
        page.evaluate("document.querySelector('.open-call-map').click()")
        panel = "document.querySelector('dialog.call-map[open]')"
        page.wait(f"{panel}?.innerText.includes('60 of 60 indexed')", 20)
        assert "unlinked search incomplete" in page.evaluate(f"{panel}.innerText")
        assert "The search stopped at its limit" in page.evaluate(f"{panel}.textContent")
        page.press("Escape")
        page.wait(f"!{panel}", 5)
        assert page.evaluate(f"{callers}.offsetWidth > 0")
        assert page.evaluate(f"{sites}.length") == 60


def _memory_evidence_db():
    import sqlite3

    db = sqlite3.connect(":memory:")
    db.executescript("""
        ATTACH ':memory:' AS code;
        CREATE TABLE element(id, part, fact_id, name);
        CREATE TABLE code.code_element(id, part, fact_id, name);
        CREATE TABLE relation(id, kind, part, fact_id, body);
        CREATE TABLE code.code_relation AS SELECT * FROM relation;
        CREATE TABLE code.code_superseded_relation(id);
    """)
    return db


def test_declaration_links_keep_scan_and_index_evidence_separate() -> None:
    from archkeel.explorer.code.callers import _mark_declarations
    from archkeel.explorer.query.projections import attach_declarations
    from archkeel.explorer.records.locations import Row

    db = _memory_evidence_db()
    try:
        db.executescript("""
            INSERT INTO element VALUES ('a', 'lib', 'sym', 'orders.get'),
                ('b', 'app', 'sym', 'other.get'),
                ('c', 'lib', 'sym_c', 'orders.other');
            INSERT INTO code.code_element VALUES ('d', 'lib', 'sym_d', 'orders.delta');
            INSERT INTO relation VALUES
                ('one', 'call', 'lib', 'site1', '{}'),
                ('two', 'call', 'lib', 'site2', '{}'),
                ('three', 'call', 'lib', 'site3', '{}'),
                ('four', 'call', 'lib', 'site4', '{}'),
                ('five', 'call', 'lib', 'site5', '{}'),
                ('six', 'call', 'lib', 'site6', '{}'),
                ('hint', 'source_call', 'lib', NULL,
                 '{"call_id":"site1","declaration_id":"sym","trust":"linked"}'),
                ('other', 'source_call', 'app', NULL,
                 '{"call_id":"site3","declaration_id":"sym","trust":"linked"}'),
                ('amb_a', 'source_call', 'lib', NULL,
                 '{"call_id":"site4","declaration_id":"sym","trust":"linked"}'),
                ('amb_c', 'source_call', 'lib', NULL,
                 '{"call_id":"site4","declaration_id":"sym_c","trust":"linked"}'),
                ('mix_ok', 'source_call', 'lib', NULL,
                 '{"call_id":"site5","declaration_id":"sym","trust":"linked"}'),
                ('mix_bad', 'source_call', 'lib', NULL,
                 '{"call_id":"site5","declaration_id":"sym","trust":"unverified"}');
            INSERT INTO code.code_relation VALUES
                ('extra', 'source_call', 'lib', NULL,
                 '{"call_id":"site2","declaration_id":"sym","trust":"linked"}'),
                ('delta_hint', 'source_call', 'lib', NULL,
                 '{"call_id":"site6","declaration_id":"sym_d","trust":"linked"}');
        """)
        items: list[Row] = [
            {"relation": r, "resolution": "source_candidate"}
            for r in ("one", "two", "three", "four", "five")
        ]
        _mark_declarations(db, "a", items, same_page=True)
        assert [(s.get("declaration_id"), s.get("declaration_origin")) for s in items] == [
            ("a", "snapshot"),
            ("a", "index"),
            (None, None),
            (None, None),
            (None, None),
        ]
        delta_item: list[Row] = [{"relation": "six", "resolution": "source_candidate"}]
        _mark_declarations(db, "d", delta_item, same_page=True)
        assert (delta_item[0].get("declaration_id"), delta_item[0].get("declaration_origin")) == (
            "d",
            "index",
        )
        live: list[Row] = [{"relation": "one", "resolution": "source_candidate"}]
        _mark_declarations(db, "a", live, same_page=False)
        assert live[0]["declaration_origin"] == "index"

        edges: list[Row] = [
            {
                "id": r,
                "kind": "call",
                "resolution": "unresolved",
                "target": None,
                "part": "lib",
                "fact_id": f"site{i}",
            }
            for i, r in enumerate(("one", "two", "three", "four", "five"), 1)
        ]
        # Resolved or already-targeted calls must never receive a declaration hint.
        resolved_edge: Row = {
            "id": "res",
            "kind": "call",
            "resolution": "resolved",
            "target": "a",
            "part": "lib",
            "fact_id": "site1",
        }
        partial_edge: Row = {
            "id": "part",
            "kind": "call",
            "resolution": "partially_resolved",
            "target": "a",
            "part": "lib",
            "fact_id": "site1",
        }
        dup_edge: Row = dict(edges[0], id="one-dup")
        attach_declarations(db, [*edges, resolved_edge, partial_edge, dup_edge])
        assert [edge.get("declaration_target") for edge in edges] == [
            {"id": "a", "name": "orders.get"},
            None,
            None,
            None,
            None,
        ]
        assert dup_edge.get("declaration_target") == {"id": "a", "name": "orders.get"}
        assert "declaration_target" not in resolved_edge
        assert "declaration_target" not in partial_edge
        assert all(e["resolution"] == "unresolved" and e["target"] is None for e in edges)

        # Superseded source_call links must not be projected.
        db.execute("INSERT INTO code.code_superseded_relation VALUES ('hint')")
        stale: list[Row] = [{"relation": "one", "resolution": "source_candidate"}]
        _mark_declarations(db, "a", stale, same_page=True)
        assert "declaration_id" not in stale[0]

        # Duplicate element identity must keep both caller and relation views open.
        db.execute("DELETE FROM code.code_superseded_relation")
        db.execute("INSERT INTO element VALUES ('duplicate','lib','sym','orders.other')")
        ambiguous_site: list[Row] = [{"relation": "one", "resolution": "source_candidate"}]
        _mark_declarations(db, "a", ambiguous_site, same_page=True)
        assert "declaration_id" not in ambiguous_site[0]
        ambiguous_edge = [dict(edges[0])]
        ambiguous_edge[0].pop("declaration_target", None)
        attach_declarations(db, ambiguous_edge)
        assert "declaration_target" not in ambiguous_edge[0]
    finally:
        db.close()


def test_evidence_reference_cases_and_negative_controls(tmp_path: Path) -> None:
    """Verify 193-site split, 2 resolved + 5 hints, same-line calls, zero-result, and rejections."""
    from unittest.mock import patch

    from archkeel.explorer.code.callers import read_callers
    from archkeel.explorer.query.projections import attach_declarations
    from archkeel.explorer.records.locations import Row

    page_path = tmp_path / "snap.sqlite"
    db = _memory_evidence_db()
    try:
        db.execute("INSERT INTO element VALUES ('target', 'pkg', 'tgt', 'pkg.target')")
        total_sites, scan_sites, file_count = 193, 179, 76
        fake_rows: list[Row] = [
            {"role": "seed", "symbol": {"id": "target", "name": "pkg.target"}, "calls": []}
        ]
        for idx in range(total_sites):
            rel_id = f"call:{idx:03d}"
            fact_id = f"site:{idx:03d}"
            file_path = f"src/mod_{idx % file_count:02d}.py"
            line = 10 if idx in (0, 76) else 20 + idx
            db.execute("INSERT INTO relation VALUES (?, 'call', 'pkg', ?, '{}')", (rel_id, fact_id))
            link = f'{{"call_id":"{fact_id}","declaration_id":"tgt","trust":"linked"}}'
            if idx < scan_sites:
                db.execute(
                    "INSERT INTO relation VALUES (?, 'source_call', 'pkg', NULL, ?)",
                    (f"sc:{idx:03d}", link),
                )
            else:
                db.execute(
                    "INSERT INTO code.code_relation VALUES (?, 'source_call', 'pkg', NULL, ?)",
                    (f"ix:{idx:03d}", link),
                )
            fake_rows.append(
                {
                    "role": "caller",
                    "symbol": {"id": f"def:{idx:03d}", "name": f"pkg.f{idx}", "is_test": False},
                    "calls": [
                        {
                            "relation": rel_id,
                            "resolution": "source_candidate",
                            "locations": [
                                {"path": file_path, "line": line, "reference": f"ref:{idx:03d}"}
                            ],
                        }
                    ],
                }
            )
        summary: tuple[Row, frozenset[str]] = (
            {"call_coverage_limitations": [], "call_coverage_limitations_total": 0},
            frozenset(),
        )
        all_items: list[Row] = []
        cursor = ""
        with (
            patch("archkeel.explorer.code.callers.open_snapshot"),
            patch(
                "archkeel.explorer.code.callers._definition_rows",
                side_effect=lambda _db, _page, keys: {k: (k, "function", None) for k in keys},
            ),
            patch(
                "archkeel.explorer.code.callers.paths",
                return_value={
                    "items": fake_rows,
                    "gaps": ["no_test_definitions_observed"],
                    "coverage": summary[0],
                },
            ),
            patch(
                "archkeel.explorer.code.callers._unlinked",
                return_value={"total": 0, "truncated": False, "items": []},
            ),
        ):
            while True:
                reply = read_callers(
                    db,
                    "target",
                    "idx-1",
                    page_path,
                    cursor,
                    summary,
                    lambda refs: {ref: f"target({ref})" for ref in refs},
                    same_page=True,
                )
                assert reply["total"] == total_sites
                all_items.extend(reply["items"])
                if reply["next_cursor"] is None:
                    break
                assert reply["next_cursor"] != cursor
                cursor = str(reply["next_cursor"])

            assert len(all_items) == 193
            assert len({item["relation"] for item in all_items}) == 193
            assert len({item["path"] for item in all_items}) == 76
            origins = [item["declaration_origin"] for item in all_items]
            assert origins.count("snapshot") == 179
            assert origins.count("index") == 14
            assert all(item["resolution"] == "source_candidate" for item in all_items)
            # Distinct calls on the same file and line keep separate IDs and text.
            same_line = [item for item in all_items if item["line"] == 10]
            assert len(same_line) == 2
            assert same_line[0]["path"] == same_line[1]["path"] == "src/mod_00.py"
            assert same_line[0]["relation"] != same_line[1]["relation"]
            assert same_line[0]["text"] != same_line[1]["text"]

            # Zero-result case keeps coverage gaps visible.
            with patch(
                "archkeel.explorer.code.callers.paths",
                return_value={
                    "items": fake_rows[:1],
                    "gaps": ["no_test_definitions_observed"],
                    "coverage": summary[0],
                },
            ):
                empty = read_callers(
                    db, "target", "idx-1", page_path, "", summary, lambda _: {}, same_page=True
                )
                assert empty["total"] == 0 and empty["items"] == [] and empty["gaps"]

            # Duplicate site identity must be rejected.
            with (
                patch(
                    "archkeel.explorer.code.callers.paths",
                    return_value={
                        "items": [fake_rows[0], fake_rows[1], fake_rows[1]],
                        "gaps": [],
                        "coverage": summary[0],
                    },
                ),
                pytest.raises(ValueError, match="duplicate call site identity"),
            ):
                read_callers(
                    db, "target", "idx-1", page_path, "", summary, lambda _: {}, same_page=True
                )

            # Stale index cursor must be rejected.
            with pytest.raises(ValueError, match="files changed"):
                read_callers(
                    db,
                    "target",
                    "idx-2",
                    page_path,
                    "idx-1:25",
                    summary,
                    lambda _: {},
                    same_page=True,
                )

        # Second reference case: 2 resolved outgoing targets + 5 declaration hints.
        outgoing: list[Row] = [
            {
                "id": f"out-res-{i}",
                "kind": "call",
                "resolution": "resolved",
                "target": f"def:res:{i}",
                "part": "pkg",
                "fact_id": f"out_res:{i}",
            }
            for i in range(2)
        ] + [
            {
                "id": f"out-hint-{i}",
                "kind": "call",
                "resolution": "unresolved",
                "target": None,
                "part": "pkg",
                "fact_id": f"site:{i:03d}",
            }
            for i in range(5)
        ]
        attach_declarations(db, outgoing)
        resolved = [e for e in outgoing if e["resolution"] == "resolved"]
        hinted = [e for e in outgoing if e.get("declaration_target")]
        assert len(resolved) == 2 and all("declaration_target" not in e for e in resolved)
        assert len(hinted) == 5 and all(
            e["resolution"] == "unresolved" and e["target"] is None for e in hinted
        )
    finally:
        db.close()


def _fake_check(tmp_path: Path, tag: str, checked_at: str) -> object:
    from archkeel.explorer.publish.current_store import InputCheck, StoreState

    return InputCheck(
        base_state=StoreState.MISSING,
        code_state=StoreState.MISSING,
        checked_at=checked_at,
        evidence_key=f"ev-{tag}",
        decision_key=f"dec-{tag}",
        code_key=f"code-{tag}",
        base_path=tmp_path / f"base-{tag}.sqlite3",
        code_path=tmp_path / f"code-{tag}.sqlite3",
        built_at_head=None,
        git_head=f"head-{tag}",
        dirty=False,
        changes=None,
    )


def test_first_answer_replacement_stops_old_build_and_close_rejects_late_start(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Replacing an in-flight build cancels the old build so `close()` never hangs."""
    import threading
    from contextlib import nullcontext

    from archkeel.explorer.code import first_answer as fa
    from archkeel.explorer.publish.current_store import InputCheck
    from archkeel.explorer.source.call_evidence import DefinitionQuery

    project = ProjectRoot.of(tmp_path, None)
    check1: InputCheck = _fake_check(tmp_path, "1", "2027-01-01T00:00:01.000000Z")  # type: ignore[assignment]
    check2: InputCheck = _fake_check(tmp_path, "2", "2027-01-01T00:00:02.000000Z")  # type: ignore[assignment]
    prepare_entered = threading.Event()
    release_prepare = threading.Event()
    build2_started = threading.Event()
    build2_stop_seen = threading.Event()

    def build(check: InputCheck) -> None:
        if check.evidence_key == "ev-2":
            build2_started.set()
            # Wait until `cancel_on_shutdown` receives our stop event via `_build.stop`.
            assert build2_stop_seen.wait(timeout=5)

    first = fa.open_first_answer(project, tmp_path / "core", False, build, lambda: None)
    monkeypatch.setattr(fa, "store_selection", lambda _p: nullcontext())

    def fake_prepare(_check: InputCheck, _lease: ExitStack) -> Path:
        prepare_entered.set()
        assert release_prepare.wait(timeout=5)
        return tmp_path / "scan.sqlite3"

    monkeypatch.setattr(first, "_prepare", fake_prepare)
    monkeypatch.setattr(fa, "open_snapshot", lambda _p: nullcontext(object()))
    monkeypatch.setattr(fa, "read_definitions", lambda _db, _req: {"items": []})

    def answer_thread() -> None:
        first.answer(DefinitionQuery("foo", None, code_layer=False), check1)

    t = threading.Thread(target=answer_thread)
    t.start()
    assert prepare_entered.wait(timeout=5)

    # While `answer(check1)` is in `_prepare`, start `build2` for `check2`.
    assert first.start(check2, retry=False)["state"] == fa.IndexState.BUILDING
    assert build2_started.wait(timeout=5)
    with first._lock:
        build2 = first._build
    assert build2 is not None and build2.identity == check2.identity()

    def watch_stop() -> None:
        if build2.stop.wait(timeout=5):
            build2_stop_seen.set()

    watcher = threading.Thread(target=watch_stop)
    watcher.start()

    # Letting `answer(check1)` replace `self._build` MUST signal `build2.stop`.
    release_prepare.set()
    t.join(timeout=5)
    watcher.join(timeout=5)
    assert not t.is_alive()
    assert build2.stop.is_set(), "replacing self._build must stop the previous build"

    # Closing stops the replacement build cleanly and rejects late `start()` without RuntimeError.
    first.close()
    assert first.start(check1, retry=False) == {"state": None, "error": None}


def test_active_code_lease_close_swap_and_out_of_order_publish(tmp_path: Path) -> None:
    """Close rejects late leases, swaps keep pinned readers alive, and newer publishes win."""
    import threading

    from archkeel.explorer.code.impact_scope import open_active_lease
    from archkeel.explorer.publish.current_store import InputCheck

    check1: InputCheck = _fake_check(tmp_path, "1", "2027-01-01T00:00:01.000000Z")  # type: ignore[assignment]
    check2: InputCheck = _fake_check(tmp_path, "2", "2027-01-01T00:00:02.000000Z")  # type: ignore[assignment]
    lease_state: dict[str, bool] = {}

    def make_builder(tag: str, check: InputCheck, gate: threading.Event | None = None):
        def _build(lease: ExitStack) -> tuple[Path, Path, object]:
            lease_state[tag] = True
            lease.callback(lease_state.__setitem__, tag, False)
            if gate is not None:
                assert gate.wait(timeout=5)
            return check.base_path, check.code_path, check.identity()

        return _build

    # (c1) Concurrent swap while reader retains `slot1`: `lease1` stays open until reader releases.
    leases = open_active_lease()
    slot1 = leases.publish(check1, make_builder("1", check1), retain=True)  # type: ignore[arg-type]
    assert lease_state["1"] is True
    leases.publish(check2, make_builder("2", check2), retain=False)  # type: ignore[arg-type]
    assert lease_state["1"] is True, "active swap must not unpin an in-flight reader's lease"
    assert lease_state["2"] is True
    assert leases.published() == check2.identity()
    leases.release(slot1)
    assert lease_state["1"] is False
    leases.close()
    assert lease_state["2"] is False

    # (c2) Out-of-order publish: older `check1` finishing after `check2` cannot overwrite active.
    leases2 = open_active_lease()
    entered1 = threading.Event()
    release1 = threading.Event()

    def slow_build1(lease: ExitStack) -> tuple[Path, Path, object]:
        lease_state["slow1"] = True
        lease.callback(lease_state.__setitem__, "slow1", False)
        entered1.set()
        assert release1.wait(timeout=5)
        return check1.base_path, check1.code_path, check1.identity()

    t1 = threading.Thread(target=lambda: leases2.publish(check1, slow_build1, retain=False))  # type: ignore[arg-type]
    t1.start()
    assert entered1.wait(timeout=5)
    leases2.publish(check2, make_builder("fast2", check2), retain=False)  # type: ignore[arg-type]
    assert leases2.published() == check2.identity()
    release1.set()
    t1.join(timeout=5)
    assert leases2.published() == check2.identity(), "older publish must not overwrite newer active"
    assert lease_state["fast2"] is True
    assert lease_state["slow1"] is False
    leases2.close()
    assert lease_state["fast2"] is False

    # (b) `close()` during an in-flight `publish()` closes its lease and rejects install.
    leases3 = open_active_lease()
    entered_close = threading.Event()
    release_close = threading.Event()
    errors: list[Exception] = []

    def in_flight(lease: ExitStack) -> tuple[Path, Path, object]:
        lease_state["late"] = True
        lease.callback(lease_state.__setitem__, "late", False)
        entered_close.set()
        assert release_close.wait(timeout=5)
        return check1.base_path, check1.code_path, check1.identity()

    def run_late() -> None:
        try:
            leases3.publish(check1, in_flight, retain=True)  # type: ignore[arg-type]
        except ValueError as exc:
            errors.append(exc)

    t2 = threading.Thread(target=run_late)
    t2.start()
    assert entered_close.wait(timeout=5)
    leases3.close()
    release_close.set()
    t2.join(timeout=5)
    assert len(errors) == 1 and "closed" in str(errors[0])
    assert lease_state["late"] is False, "late lease must be closed immediately after close()"
    assert leases3.published() is None


def test_union_all_batches_stay_within_sqlite_999_variable_limit() -> None:
    """Two-branch UNION ALL batch queries bind <= 900 variables (never exceeding SQLite's 999)."""
    import sqlite3

    from archkeel.explorer.code.callers import _attach_unavailable_contexts, _definition_rows
    from archkeel.explorer.records.locations import Row, _batch_locations

    raw = sqlite3.connect(":memory:")
    raw.execute("ATTACH DATABASE ':memory:' AS code")
    for schema in ("main", "code"):
        raw.execute(f"CREATE TABLE {schema}.source_file (file_id INTEGER, path TEXT, digest TEXT)")
        raw.execute(f"CREATE TABLE {schema}.location (ref_id TEXT, file_id INTEGER, line INTEGER)")
    raw.execute("CREATE TABLE main.element (id TEXT, name TEXT, kind TEXT, part TEXT, parent TEXT)")
    raw.execute(
        "CREATE TABLE code.code_element (id TEXT, name TEXT, kind TEXT, part TEXT, parent TEXT)"
    )
    raw.execute("INSERT INTO main.source_file VALUES (1, 'a.py', 'd1')")
    raw.execute("INSERT INTO code.source_file VALUES (1, 'b.py', 'd2')")
    count = 600
    for i in range(count):
        raw.execute(
            "INSERT INTO main.element VALUES (?, ?, 'function', 'pkg', NULL)",
            (f"def:{i}", f"f{i}"),
        )
        raw.execute("INSERT INTO main.location VALUES (?, 1, ?)", (f"ref:{i}", i + 1))
        raw.execute("INSERT INTO code.location VALUES (?, 1, ?)", (f"cref:{i}", i + 1))

    max_vars = [0]

    class _CheckedDB:
        def execute(self, sql: str, params: object = ()) -> sqlite3.Cursor:
            size = len(params) if isinstance(params, (list, tuple)) else 0
            assert size <= 999, f"SQL bound {size} variables (> 999): {sql[:80]}"
            max_vars[0] = max(max_vars[0], size)
            return raw.execute(sql, params)  # type: ignore[arg-type]

    checked = _CheckedDB()
    try:
        keys = [f"def:{i}" for i in range(count)]
        matched = _definition_rows(checked, checked, keys)  # type: ignore[arg-type]
        assert len(matched) == count

        entries: list[tuple[Row, str]] = [
            ({"caller": f"def:{i}", "text": "x()", "path": "a.py", "line": i + 1}, f"ref:{i}")
            for i in range(count)
        ]
        _attach_unavailable_contexts(checked, checked, entries)  # type: ignore[arg-type]
        assert all(item["source_state"] == "snapshot" for item, _ in entries)

        refs = [f"ref:{i}" for i in range(count)]
        locs = _batch_locations(checked, refs, include_code=True)  # type: ignore[arg-type]
        assert len(locs) == count
        assert max_vars[0] == 900
    finally:
        raw.close()
