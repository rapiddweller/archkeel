# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded paging, per-page source caching, and browser scenarios for the Studio call map."""

from __future__ import annotations

import hashlib
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

import pytest
from explorer_support import browser
from test_studio_callers import _callers, _element
from test_verdict_after_draft import _project, _studio

from archkeel.explorer.code.callers import read_callers
from archkeel.explorer.query.dispatch import _caller_lines
from archkeel.explorer.records.locations import Row, location_reference, source_excerpt


def _many_python(n_sites: int, n_files: int) -> dict[str, str]:
    files = {
        "pyproject.toml": '[project]\nname = "shop"\nversion = "1"\nrequires-python = ">=3.11"\n',
        "shop/__init__.py": "",
        "shop/price.py": "def total(n: int) -> int:\n    return n\n",
    }
    per_file: list[list[int]] = [[] for _ in range(n_files)]
    for i in range(n_sites):
        per_file[i % n_files].append(i)
    for file_index, indices in enumerate(per_file):
        if not indices:
            continue
        files[f"shop/mod_{file_index:02d}.py"] = "from shop.price import total\n\n\n" + "\n\n".join(
            f"def pay_{idx}() -> int:\n    return total({idx})\n" for idx in indices
        )
    return files


def _source_db(root: Path, contents: dict[str, str]) -> tuple[sqlite3.Connection, dict[str, int]]:
    db = sqlite3.connect(":memory:")
    db.executescript("""
        ATTACH ':memory:' AS code;
        CREATE TABLE source_file(file_id INTEGER, path TEXT, digest TEXT);
        CREATE TABLE location(ref_id TEXT, file_id INTEGER, line INTEGER);
        CREATE TABLE code.source_file(file_id INTEGER, path TEXT, digest TEXT);
        CREATE TABLE code.location(ref_id TEXT, file_id INTEGER, line INTEGER);
    """)
    sites: dict[str, int] = {}
    for file_id, (rel, text) in enumerate(contents.items(), 1):
        full = root / rel
        full.parent.mkdir(parents=True, exist_ok=True)
        full.write_bytes(text.encode("utf-8"))
        digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
        db.execute("INSERT INTO source_file VALUES (?, ?, ?)", (file_id, rel, digest))
        for line_no in range(1, len(text.splitlines()) + 1):
            ref = location_reference(rel, line_no)
            db.execute("INSERT INTO location VALUES (?, ?, ?)", (ref, file_id, line_no))
            sites[ref] = line_no
    return db, sites


def test_per_page_source_cache_hashes_each_file_once_and_matches_uncached(tmp_path: Path) -> None:
    long_line = "x" * 4200
    contents = {
        "a.py": f"line1\r\n{long_line}\r\nline3\n",
        "b.py": "def f():\n    return 1\n",
        "edited.py": "one\ntwo\nthree\n",
    }
    db, sites = _source_db(tmp_path, contents)
    try:
        (tmp_path / "edited.py").write_text("changed\n", encoding="utf-8")

        uncached = {
            ref: source_excerpt(
                db, tmp_path, {"reference": ref, "start": line, "limit": 1}, include_code=True
            )["lines"][0]
            for ref, line in sites.items()
            if "edited.py" not in source_excerpt_path(db, ref)
        }
        opens = 0
        orig_open = Path.open

        def count_open(self: Path, *args: object, **kwargs: object) -> object:
            nonlocal opens
            if self.is_relative_to(tmp_path):
                opens += 1
            return orig_open(self, *args, **kwargs)  # type: ignore[arg-type]

        with patch.object(Path, "open", count_open):
            cached = _caller_lines(db, tmp_path, sites)

        # Three files opened once each, instead of once per line (8 lines total).
        assert opens == 3
        assert cached == uncached
        # The edited file lost only its own lines.
        assert not any(
            ref in cached for ref in sites if "edited.py" in source_excerpt_path(db, ref)
        )

        # A subsequent call builds a fresh cache and sees a new edit immediately.
        (tmp_path / "b.py").write_text("modified\n", encoding="utf-8")
        refreshed = _caller_lines(db, tmp_path, sites)
        assert not any(ref in refreshed for ref in sites if "b.py" in source_excerpt_path(db, ref))
        assert any(ref in refreshed for ref in sites if "a.py" in source_excerpt_path(db, ref))

        # Truncation flag matches between cached and uncached reads.
        long_ref = location_reference("a.py", 2)
        cache: dict[tuple[str, str], tuple[dict[int, tuple[str, bool]], int] | str] = {}
        plain = source_excerpt(db, tmp_path, {"reference": long_ref, "start": 1, "limit": 3})
        hit1 = source_excerpt(
            db, tmp_path, {"reference": long_ref, "start": 1, "limit": 3}, checked_files=cache
        )
        hit2 = source_excerpt(
            db, tmp_path, {"reference": long_ref, "start": 2, "limit": 1}, checked_files=cache
        )
        assert hit1 == plain
        assert hit2["truncated_lines"] == [2]
        assert hit2["lines"] == [plain["lines"][1]]

        # Files larger than _CHECKED_FILE_MAX_BYTES fall back to streaming without caching lines.
        big_text = ("def g():\n    return 1\n") + ("# " + "y" * 100 + "\n") * 11_000
        big_db, big_sites = _source_db(tmp_path / "big", {"big.py": big_text})
        try:
            big_cache: dict[tuple[str, str], tuple[dict[int, tuple[str, bool]], int] | str] = {}
            big_ref = location_reference("big.py", 2)
            out = source_excerpt(
                big_db,
                tmp_path / "big",
                {"reference": big_ref, "start": 2, "limit": 1},
                checked_files=big_cache,
            )
            assert out["lines"] == ["    return 1"]
            assert big_cache == {}
            assert big_sites[big_ref] == 2
        finally:
            big_db.close()

        # A final non-empty line without trailing newline is counted even when
        # omitted from cache_lines.
        nl_db, _ = _source_db(tmp_path / "no_nl", {"no_nl.py": "alpha\nbeta"})
        try:
            nl_cache: dict[tuple[str, str], tuple[dict[int, tuple[str, bool]], int] | str] = {}
            ref1 = location_reference("no_nl.py", 1)
            ref2 = location_reference("no_nl.py", 2)
            first = source_excerpt(
                nl_db,
                tmp_path / "no_nl",
                {"reference": ref1, "start": 1, "limit": 1},
                checked_files=nl_cache,
                cache_lines=frozenset({1}),
            )
            second = source_excerpt(
                nl_db,
                tmp_path / "no_nl",
                {"reference": ref2, "start": 2, "limit": 1},
                checked_files=nl_cache,
                cache_lines=frozenset({1}),
            )
            assert first["lines"] == ["alpha"]
            assert second["lines"] == ["beta"]
        finally:
            nl_db.close()
    finally:
        db.close()


def source_excerpt_path(db: sqlite3.Connection, ref: str) -> str:
    row = db.execute(
        "SELECT sf.path FROM location l JOIN source_file sf ON sf.file_id=l.file_id "
        "WHERE l.ref_id=?",
        (ref,),
    ).fetchone()
    return str(row[0]) if row else ""


@pytest.mark.parametrize("total_sites", [0, 1, 50, 193, 250, 251, 1050])
def test_read_callers_bounds_and_completes_all_scenarios(tmp_path: Path, total_sites: int) -> None:
    db = sqlite3.connect(":memory:")
    try:
        db.executescript("""
            ATTACH ':memory:' AS code;
            CREATE TABLE element(id, part, fact_id, name);
            CREATE TABLE code.code_element(id, part, fact_id, name);
            CREATE TABLE relation(id, kind, part, fact_id, body);
            CREATE TABLE code.code_relation AS SELECT * FROM relation;
            CREATE TABLE code.code_superseded_relation(id);
        """)
        rows: list[Row] = [
            {"role": "seed", "symbol": {"id": "tgt", "name": "pkg.target"}, "calls": []}
        ]
        for idx in range(total_sites):
            rows.append(
                {
                    "role": "caller",
                    "symbol": {"id": f"c:{idx}", "name": f"pkg.f{idx}", "is_test": False},
                    "calls": [
                        {
                            "relation": f"r:{idx}",
                            "resolution": "resolved",
                            "locations": [
                                {
                                    "path": f"pkg/m_{idx % 12}.py",
                                    "line": idx + 1,
                                    "reference": f"ref:{idx}",
                                }
                            ],
                        }
                    ],
                }
            )
        summary: tuple[Row, frozenset[str]] = (
            {"call_coverage_limitations": [], "call_coverage_limitations_total": 0},
            frozenset(),
        )
        with (
            patch("archkeel.explorer.code.callers.open_snapshot"),
            patch(
                "archkeel.explorer.code.callers._definition_rows",
                side_effect=lambda _db, _page, keys: {k: (k, "function", None) for k in keys},
            ),
            patch(
                "archkeel.explorer.code.callers.paths",
                return_value={"items": rows, "gaps": [], "coverage": summary[0]},
            ),
            patch(
                "archkeel.explorer.code.callers._unlinked",
                return_value={"total": 0, "truncated": False, "items": []},
            ),
        ):
            for bad in (0, -1, 251, True):
                with pytest.raises(ValueError, match="invalid limit"):
                    read_callers(
                        db,
                        "tgt",
                        "idx",
                        tmp_path / "p.sqlite",
                        "",
                        summary,
                        lambda _: {},
                        same_page=True,
                        limit=bad,
                    )

            # Default page size remains 25.
            default = read_callers(
                db,
                "tgt",
                "idx",
                tmp_path / "p.sqlite",
                "",
                summary,
                lambda refs: {r: f"t({r})" for r in refs},
                same_page=True,
            )
            assert len(default["items"]) == min(total_sites, 25)
            assert default["total"] == total_sites

            # Bounded 250-site map paging reaches every single site without overlap.
            cursor = ""
            seen: list[str] = []
            pages = 0
            while True:
                reply = read_callers(
                    db,
                    "tgt",
                    "idx",
                    tmp_path / "p.sqlite",
                    cursor,
                    summary,
                    lambda refs: {r: f"t({r})" for r in refs},
                    same_page=True,
                    limit=250,
                )
                pages += 1
                assert len(reply["items"]) <= 250
                seen.extend(str(item["relation"]) for item in reply["items"])
                if reply["next_cursor"] is None:
                    break
                cursor = str(reply["next_cursor"])
            expected_pages = max(1, (total_sites + 249) // 250)
            assert pages == expected_pages
            assert len(seen) == len(set(seen)) == total_sites
    finally:
        db.close()


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_list_to_map_cursor_reaches_all_251_sites_and_tabs_stay_isolated(tmp_path: Path) -> None:
    root = _project(tmp_path / "shop", _many_python(251, 30))
    with _studio(root, tmp_path / "cache") as port:
        total = _element(port, "total")
        # Default API stays at 25; map request with limit=250 leaves exactly 1 site for page 2.
        list_page = _callers(port, total)
        assert list_page["total"] == 251 and len(list_page["items"]) == 25
        map_rest = _callers(port, total, cursor=list_page["next_cursor"], limit="225")
        assert len(map_rest["items"]) == 225 and map_rest["next_cursor"] is not None
        tail = _callers(port, total, cursor=map_rest["next_cursor"], limit="250")
        assert len(tail["items"]) == 1 and tail["next_cursor"] is None
        combined = [
            s["relation"] for s in (*list_page["items"], *map_rest["items"], *tail["items"])
        ]
        assert len(set(combined)) == 251

        # Two simultaneous tabs paging independently never mix or lose sites.
        def walk_tab(_tab: int) -> list[str]:
            first = _callers(port, total, limit="250")
            items = [s["relation"] for s in first["items"]]
            nxt = _callers(port, total, cursor=first["next_cursor"], limit="250")
            items.extend(s["relation"] for s in nxt["items"])
            assert nxt["next_cursor"] is None
            return items

        with ThreadPoolExecutor() as pool:
            tabs = list(pool.map(walk_tab, range(2)))
        assert tabs[0] == tabs[1] == combined

        # In Chromium: list (25) -> Call map (limit=225) -> Load more (251).
        with browser(tmp_path / "profile") as page:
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
            # Capture caller request URLs without altering responses.
            page.evaluate(
                "(() => { window.__akCallerUrls = []; const orig = window.fetch;"
                " window.fetch = (u, o) => { if (String(u).includes('/api/v1/callers'))"
                " window.__akCallerUrls.push(String(u)); return orig(u, o); }; })()"
            )
            page.evaluate(f"{callers}.querySelector('summary').click()")
            page.wait(f"{callers}.querySelectorAll('.inspector-relation').length === 25", 60)
            page.evaluate("document.querySelector('.open-call-map').click()")
            panel = "document.querySelector('dialog.call-map[open]')"
            page.wait(f"{panel}?.innerText.includes('250 of 251 indexed')", 20)
            page.evaluate(
                f"[...{panel}.querySelectorAll('button')]"
                ".find(b => b.innerText === 'Load more sites').click()"
            )
            page.wait(f"{panel}?.innerText.includes('251 of 251 indexed')", 20)
            urls = page.evaluate("window.__akCallerUrls")
            in_urls = [u for u in urls if "direction=out" not in u]
            out_urls = [u for u in urls if "direction=out" in u]
            assert len(in_urls) == 3, urls
            assert len(out_urls) == 1 and "limit=250" in out_urls[0], out_urls
            assert "limit=" not in in_urls[0], in_urls[0]
            assert "limit=225" in in_urls[1] and "cursor=" in in_urls[1], in_urls[1]
            assert "limit=250" in in_urls[2] and "cursor=" in in_urls[2], in_urls[2]
            # Exact uniqueness in the caller list after switching back.
            page.press("Escape")
            page.wait(f"!{panel}", 5)
            page.wait(f"{callers}.querySelectorAll('.inspector-relation').length === 251", 20)
            unique = page.evaluate(
                f"new Set([...{callers}.querySelectorAll('.inspector-relation')]"
                ".map(el => el.dataset.relationId)).size"
            )
            assert unique == 251
            # Switching definitions cancels in-flight map requests cleanly without leaking rows.
            page.evaluate(
                "(() => { const orig = window.fetch;"
                " window.__akAborted = 0;"
                " window.fetch = (u, o) => {"
                "   if (String(u).includes('/api/v1/callers') && o?.signal) {"
                "     o.signal.addEventListener('abort', () => { window.__akAborted++; });"
                "     return new Promise(() => {});"
                "   }"
                "   return orig(u, o);"
                " }; })()"
            )
            select_pay0 = (
                f"[...{callers}.querySelectorAll('button')]"
                ".find(b => b.innerText.includes('pay_0'))"
            )
            page.wait(f"Boolean({select_pay0})", 10)
            page.evaluate(f"{select_pay0}.click()")
            page.wait(
                "document.querySelector('#selection-details h2')?.textContent === 'pay_0'", 20
            )
            page.evaluate("document.querySelector('.open-call-map').click()")
            page.wait(f"{panel} !== null", 10)
            page.wait("Boolean(window.__akCallerUrls.length === 4)", 5)
            # Close modal while pay_0's request is still pending, then switch to pay_30 via search.
            page.press("Escape")
            page.wait(f"!{panel}", 5)
            page.evaluate(
                "(() => {"
                "  const d = document.querySelector('.studio-structure-search');"
                "  if (d && !d.open) d.querySelector('summary').click();"
                "  document.getElementById('search').value = 'pay_30';"
                "  document.getElementById('search-form').requestSubmit();"
                "})()"
            )
            other_btn = (
                "[...document.querySelectorAll('.studio-search-results li button')]"
                ".find(b => b.innerText.includes('pay_30'))"
            )
            page.wait(f"Boolean({other_btn})", 20)
            page.evaluate(f"{other_btn}.click()")
            page.wait(
                "document.querySelector('#selection-details h2')?.textContent === 'pay_30'", 20
            )
            page.wait("window.__akAborted >= 1", 10)
            assert "pay_0" not in page.evaluate(
                "document.querySelector('#selection-details').innerText"
            )


@pytest.mark.usefixtures("release_core")
def test_callers_uses_single_check_identity_and_parallel_directions(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
) -> None:
    """Verification Studio checks identity once per callers request and runs in/out in parallel."""
    import time
    from concurrent.futures import ThreadPoolExecutor
    from contextlib import ExitStack
    from threading import Barrier

    from archkeel.exchange.core_binding import ProjectRoot
    from archkeel.exchange.scan import ScanOptions
    from archkeel.explorer.code.operations import open_code_tools
    from archkeel.explorer.http.callers import callers_response
    from archkeel.explorer.publish import current_store
    from archkeel.explorer.publish.prepare import prepare_live

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    contract = (
        '{"schema":"archkeel-contract-6","id":"shop","responsibilities":["Shop"],'
        '"rules":[{"kind":"no_component_cycles","id":"NO-CYCLES","rationale":"Acyclic",'
        '"provenance":["README.md"],"decided_by":"agent"}]}\n'
    )
    root = _project(
        tmp_path / "shop",
        {
            "README.md": "# Shop\n",
            "pyproject.toml": (
                '[project]\nname = "shop"\nversion = "1"\nrequires-python = ">=3.11"\n'
            ),
            ".archkeel.json": contract,
            "shop/__init__.py": "",
            "shop/price.py": "def total(n: int) -> int:\n    return n\n",
            "shop/cart.py": "from shop.price import total\n\n\n"
            "def pay() -> int:\n    return total(1)\n",
        },
    )
    project = ProjectRoot.of(root, None)
    with ExitStack() as lease:
        page, _ = prepare_live(project, release_core, ScanOptions(), {}, lease=lease)
        tools = open_code_tools(project, release_core, False, None, lease)
        with sqlite3.connect(page) as db:
            row = db.execute(
                "SELECT id FROM element WHERE name LIKE '%.total' AND kind='function'"
            ).fetchone()
            assert row is not None
            total_id = str(row[0])

        # Warm the code index first.
        def poll(direction: str = "in") -> dict[str, object]:
            end = time.monotonic() + 60
            while True:
                ans = callers_response(
                    tools.callers,
                    lambda: (_ for _ in ()).throw(AssertionError("confirm() must not re-run")),
                    page,
                    {"element": total_id, "direction": direction, "limit": "25"},
                )
                if ans.get("index_state") != "building":
                    return ans
                assert time.monotonic() < end
                time.sleep(0.05)

        warm = poll("in")
        assert warm["index_state"] == "complete" and warm["page_change"] is None, warm

        # 1. Single check-identity subprocess on warm Verification Studio callers request.
        calls: list[dict[str, object]] = []
        orig_check = current_store._call_check_identity

        def spy_check(*args: object, **kwargs: object) -> current_store.InputCheck:
            calls.append(dict(kwargs))
            return orig_check(*args, **kwargs)  # type: ignore[arg-type]

        monkeypatch.setattr(current_store, "_call_check_identity", spy_check)
        ans = poll("in")
        assert ans["page_change"] is None and ans["total"] == 1
        assert len(calls) == 1 and calls[0].get("include_verification") is True, calls

        # 2. Parallel `in` + `out` callers requests execute check-identity concurrently.
        barrier = Barrier(2, timeout=10)

        def concurrent_check(*args: object, **kwargs: object) -> current_store.InputCheck:
            barrier.wait()
            return orig_check(*args, **kwargs)  # type: ignore[arg-type]

        monkeypatch.setattr(current_store, "_call_check_identity", concurrent_check)
        with ThreadPoolExecutor(max_workers=2) as pool:
            f_in = pool.submit(poll, "in")
            f_out = pool.submit(poll, "out")
            res_in, res_out = f_in.result(), f_out.result()
        assert res_in["total"] == 1 and res_out["total"] == 0

        # 3. Contract edit is still detected via the single check-identity call.
        monkeypatch.setattr(current_store, "_call_check_identity", orig_check)
        (root / ".archkeel.json").write_text(
            contract.replace("Acyclic", "Acyclic updated"), encoding="utf-8"
        )
        after_contract = poll("in")
        assert after_contract["page_change"] is not None, after_contract

        # 4. Source edit is still detected via the single check-identity call.
        (root / ".archkeel.json").write_text(contract, encoding="utf-8")
        assert poll("in")["page_change"] is None
        with (root / "shop/cart.py").open("a", encoding="utf-8") as fh:
            fh.write("\n# edited\n")
        after_source = poll("in")
        assert after_source["page_change"] is not None, after_source
