# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3352: exact nested and decorated caller navigation without namesake substitution."""

from __future__ import annotations

import hashlib
import json
import sqlite3
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlencode

import pytest
from explorer_support import Browser, browser
from studio_dataset import _new_studio_store
from test_verdict_after_draft import _api, _project, _studio

from archkeel.explorer.code.callers import _attach_unavailable_context
from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.records.locations import Row, location_reference

pytestmark = pytest.mark.usefixtures("studio_assets")

TARGET_PY = (
    "def validate(value):\n"
    "    return value is not None\n"
    "\n"
    "def read(value):\n"
    "    def check():\n"
    "        return validate(value)\n"
    "    return check()\n"
    "\n"
    "def wrap(fn):\n"
    "    return fn\n"
    "\n"
    "@wrap\n"
    "def decorated(value):\n"
    "    return validate(value)\n"
)

OTHER_PY = (
    "def validate(value):\n"
    "    return value != ''\n"
    "\n"
    "def check():\n"
    "    return validate('x')\n"
    "\n"
    "def entry():\n"
    "    return check()\n"
)

PROBE_FILES = {
    "pyproject.toml": '[project]\nname = "probe"\nversion = "1"\nrequires-python = ">=3.11"\n',
    "probe/__init__.py": "",
    "probe/target.py": TARGET_PY,
    "probe/other.py": OTHER_PY,
}


def _select_search(page: Browser, query: str, qualified: str, heading: str) -> None:
    page.evaluate(
        "(() => { const input = document.getElementById('search');"
        f" input.value = {json.dumps(query)};"
        " document.getElementById('search-form').requestSubmit(); })()"
    )
    row = (
        "[...document.querySelectorAll('.studio-search-results li')]"
        f".find(li => li.textContent.includes({json.dumps(qualified)}))"
    )
    page.wait(f"{row} !== undefined", 20)
    page.evaluate(f"{row}.querySelector('button').click()")
    page.wait(
        f"document.querySelector('#selection-details h2')?.textContent === {json.dumps(heading)}",
        20,
    )


def _open_callers(page: Browser, scope: str = "#selection-details") -> None:
    callers = f"document.querySelector({json.dumps(scope + ' .inspector-callers')})"
    page.wait(f"{callers} !== null", 20)
    page.evaluate(f"if (!{callers}.open) {callers}.querySelector('summary').click()")
    page.wait(f"{callers}.textContent.includes('Checked ')", 60)


def _wait_callers(port: int, element: str) -> dict[str, object]:
    query = "/api/v1/callers?" + urlencode({"element": element})
    end = time.monotonic() + 60
    while True:
        status, answer = _api(port, "GET", query)
        assert status == 200, answer
        if answer["index_state"] != "building":
            return answer
        assert time.monotonic() < end, answer
        time.sleep(0.05)


def test_unavailable_context_distinguishes_missing_changed_and_stale_sources() -> None:
    db = sqlite3.connect(":memory:")
    page_db = sqlite3.connect(":memory:")
    try:
        for conn in (db, page_db):
            conn.executescript(
                "CREATE TABLE element(id, name, kind, parent);"
                "CREATE TABLE source_file(file_id, path, digest);"
                "CREATE TABLE location(loc_id, ref_id, file_id, line);"
            )
        db.executescript(
            "ATTACH ':memory:' AS code;"
            "CREATE TABLE code.code_element(id, name, kind, parent);"
            "CREATE TABLE code.source_file(file_id, path, digest);"
            "CREATE TABLE code.location(loc_id, ref_id, file_id, line);"
        )
        ref = location_reference("probe/target.py", 6)
        new_ref = location_reference("probe/target.py", 10)
        db.executescript(
            "INSERT INTO element VALUES "
            "('definition:read','probe.target.read','function','module:t');"
            "INSERT INTO code.code_element VALUES "
            "('definition:check','probe.target.read.check','function','definition:read'),"
            "('definition:dec','probe.target.decorated','function','module:t');"
            "INSERT INTO element VALUES "
            "('definition:renamed','probe.other.yap','function','module:o');"
            "INSERT INTO source_file VALUES (1,'probe/target.py','digest-a');"
            f"INSERT INTO location VALUES (1,'{ref}',1,6);"
            "INSERT INTO code.source_file VALUES (1,'probe/target.py','digest-a');"
            f"INSERT INTO code.location VALUES (1,'{new_ref}',1,10);"
        )
        page_db.executescript(
            "INSERT INTO element VALUES "
            "('definition:read','probe.target.read','function','module:t');"
            "INSERT INTO element VALUES "
            "('definition:renamed','probe.other.pay','function','module:o');"
            "INSERT INTO source_file VALUES (1,'probe/target.py','digest-a');"
            f"INSERT INTO location VALUES (1,'{ref}',1,6);"
        )

        # 1. Nested caller missing from scan snapshot, verified snapshot source available.
        nested: Row = {
            "caller": "definition:check",
            "caller_name": "probe.target.read.check",
            "on_page": False,
            "path": "probe/target.py",
            "line": 6,
            "text": "return validate(value)",
        }
        _attach_unavailable_context(db, page_db, nested, ref)
        assert nested["unavailable_reason"] == "missing_from_scan"
        assert nested["enclosing_name"] == "probe.target.read"
        assert nested["source_state"] == "snapshot"
        assert nested["source_reference"] == ref

        # 2. Decorated caller with module parent must not publish enclosing_name.
        decorated: Row = {
            "caller": "definition:dec",
            "caller_name": "probe.target.decorated",
            "on_page": False,
            "path": "probe/target.py",
            "line": 6,
            "text": "return validate(value)",
        }
        _attach_unavailable_context(db, page_db, decorated, ref)
        assert decorated["unavailable_reason"] == "missing_from_scan"
        assert "enclosing_name" not in decorated
        assert decorated["source_state"] == "snapshot"

        # 3. Renamed definition at the same ID.
        renamed: Row = {
            "caller": "definition:renamed",
            "caller_name": "probe.other.yap",
            "on_page": False,
            "path": "probe/target.py",
            "line": 6,
            "text": None,
        }
        _attach_unavailable_context(db, page_db, renamed, ref)
        assert renamed["unavailable_reason"] == "changed_since_scan"
        assert renamed["source_state"] == "file_changed"
        assert "source_reference" not in renamed

        # 4. Call site only in the newer code index (not in snapshot).
        index_only: Row = {
            "caller": "definition:fresh",
            "caller_name": "probe.target.fresh",
            "on_page": False,
            "path": "probe/target.py",
            "line": 10,
            "text": "return validate(x)",
        }
        _attach_unavailable_context(db, page_db, index_only, new_ref)
        assert index_only["unavailable_reason"] == "not_on_page"
        assert index_only["source_state"] == "index_only"
        assert "source_reference" not in index_only

        # 5. Digest mismatch between snapshot and live index blocks stale source_reference.
        page_db.execute("UPDATE source_file SET digest='digest-old'")
        stale: Row = {
            "caller": "definition:check",
            "caller_name": "probe.target.read.check",
            "on_page": False,
            "path": "probe/target.py",
            "line": 6,
            "text": "return validate(value)",
        }
        _attach_unavailable_context(db, page_db, stale, ref)
        assert stale["source_state"] == "file_changed"
        assert "source_reference" not in stale
    finally:
        db.close()
        page_db.close()


@pytest.mark.usefixtures("release_core")
def test_nested_and_decorated_callers_open_verified_source_without_substitution(
    tmp_path: Path,
) -> None:
    root = _project(tmp_path / "probe", PROBE_FILES)
    with (
        _studio(root, tmp_path / "cache") as port,
        browser(tmp_path / "profile", width=1400) as page,
    ):
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        _select_search(page, "validate", "probe.target.validate", "validate")
        _open_callers(page)

        nested_row = '.inspector-relation[data-on-page="false"]'
        text = str(page.evaluate("document.querySelector('.inspector-callers').innerText"))
        assert "2 call sites)" in text, text
        assert "probe.target.read.check" in text, text
        assert "Enclosing: probe.target.read" in text, text
        assert "probe.target.decorated" in text, text
        assert "missing from the scan snapshot" in text, text
        assert "probe.other.check" not in text, text
        # No Select button may substitute `read`, `other.check`, or binding `decorated`.
        select_buttons = page.evaluate(
            "[...document.querySelectorAll('.inspector-callers .inspector-relation button')]"
            ".map(b => b.textContent)"
        )
        assert select_buttons == ["Open probe/target.py:6", "Open probe/target.py:14"], (
            select_buttons
        )

        # Open verified source for nested caller at line 6.
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Open probe/target.py:6').click()"
        )
        marked = f"{nested_row} .source .marked"
        page.wait(f"document.querySelector({json.dumps(marked)}) !== null", 20)
        marked_text = str(
            page.evaluate(f"document.querySelector({json.dumps(marked)}).textContent")
        )
        assert marked_text.startswith("6: ") and "validate(value)" in marked_text, marked_text
        excerpt = str(
            page.evaluate(
                f"document.querySelector({json.dumps(nested_row + ' .source pre')}).textContent"
            )
        )
        assert "def read(value):" in excerpt and "def check():" in excerpt, excerpt
        assert (
            page.evaluate("document.querySelector('#selection-details h2')?.textContent")
            == "validate"
        )
        # Hide and open decorated caller at line 14.
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Hide probe/target.py:6').click()"
        )
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Open probe/target.py:14').click()"
        )
        page.wait("document.querySelector('.inspector-callers .source .marked') !== null", 20)
        dec_marked = str(
            page.evaluate(
                "document.querySelector('.inspector-callers .source .marked').textContent"
            )
        )
        assert dec_marked.startswith("14: ") and "validate(value)" in dec_marked, dec_marked
        dec_excerpt = str(
            page.evaluate("document.querySelector('.inspector-callers .source pre').textContent")
        )
        assert "@wrap" in dec_excerpt and "def decorated(value):" in dec_excerpt, dec_excerpt

        # Negative control: edit probe/target.py after loading callers; refuse stale source.
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Hide probe/target.py:14').click()"
        )
        (root / "probe/target.py").write_text(TARGET_PY + "\n# edited on disk\n", encoding="utf-8")
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Open probe/target.py:6').click()"
        )
        page.wait(
            "document.querySelector('.inspector-callers .source [role=\"alert\"]') !== null", 20
        )
        alert = str(
            page.evaluate(
                "document.querySelector('.inspector-callers .source [role=\"alert\"]').textContent"
            )
        )
        assert "Could not load source" in alert, alert
        assert page.evaluate("document.querySelector('.inspector-callers .source pre')") is None

        # Re-read callers against the edited file: no stale snapshot source_reference allowed.
        _, found = _api(
            port, "GET", "/api/v1/search?" + urlencode({"text": "validate", "limit": 20})
        )
        [target_val] = [i for i in found["items"] if i["name"] == "probe.target.validate"]
        refreshed = _wait_callers(port, target_val["id"])
        items = refreshed["items"]
        assert isinstance(items, list), refreshed
        for site in items:
            assert site.get("source_state") in ("file_changed", "index_only"), site
            assert "source_reference" not in site, site


@pytest.mark.usefixtures("release_core")
def test_bidirectional_navigation_preserves_selection_scroll_and_history(tmp_path: Path) -> None:
    root = _project(tmp_path / "probe", PROBE_FILES)
    with (
        _studio(root, tmp_path / "cache") as port,
        browser(tmp_path / "profile", width=1280, height=560) as page,
    ):
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        _select_search(page, "validate", "probe.other.validate", "validate")
        _open_callers(page)

        # Scroll down inside the inspector before navigating forward.
        scroll_expr = (
            "(document.querySelector('#selection-details .studio-inspector-content')"
            " ?? document.querySelector('#selection-details .inspector'))"
        )
        scrolled = page.evaluate(
            f"(() => {{ const el = {scroll_expr};"
            " el.scrollTop = Math.min(180, el.scrollHeight - el.clientHeight);"
            " return el.scrollTop; })()"
        )
        assert scrolled > 0, f"expected scrollable inspector, got scrollTop={scrolled}"

        # Navigate validate -> check -> entry.
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Select probe.other.check').click()"
        )
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'check'", 20)
        assert "Back to validate" in str(
            page.evaluate("document.querySelector('#selection-details').innerText")
        )

        _open_callers(page)
        page.evaluate(
            "[...document.querySelectorAll('.inspector-callers button')]"
            ".find(b => b.textContent === 'Select probe.other.entry').click()"
        )
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'entry'", 20)
        assert "Back to check" in str(
            page.evaluate("document.querySelector('#selection-details').innerText")
        )

        # Go back entry -> check (history still offers Back to validate, callers reopened).
        page.evaluate(
            "[...document.querySelectorAll('#selection-details button')]"
            ".find(b => b.textContent === 'Back to check').click()"
        )
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'check'", 20)
        assert "Back to validate" in str(
            page.evaluate("document.querySelector('#selection-details').innerText")
        )
        page.wait("document.querySelector('.inspector-callers')?.open === true", 20)

        # Go back check -> validate (callers reopened, scrollTop preserved).
        page.evaluate(
            "[...document.querySelectorAll('#selection-details button')]"
            ".find(b => b.textContent === 'Back to validate').click()"
        )
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'validate'", 20)
        page.wait(
            "document.querySelector('.inspector-callers')?.textContent.includes('probe.other.check')",
            60,
        )
        page.wait(f"Math.abs({scroll_expr}.scrollTop - {scrolled}) <= 4", 10)


def test_selectable_nested_caller_navigates_bidirectionally(
    tmp_path: Path, native_schema: str
) -> None:
    """When a scan publishes a nested caller on the page, navigate to its exact ID and back."""
    target_file = "probe/target.py"
    other_file = "probe/other.py"
    (tmp_path / target_file).parent.mkdir(parents=True)
    (tmp_path / target_file).write_text(TARGET_PY, encoding="utf-8")
    (tmp_path / other_file).write_text(OTHER_PY, encoding="utf-8")
    target_digest = hashlib.sha256(TARGET_PY.encode()).hexdigest()
    other_digest = hashlib.sha256(OTHER_PY.encode()).hexdigest()
    snapshot = tmp_path / "nested.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?),(2,?,?)",
            (target_file, target_digest, other_file, other_digest),
        )
        ref_val = location_reference(target_file, 1)
        ref_read = location_reference(target_file, 4)
        ref_check = location_reference(target_file, 5)
        ref_call = location_reference(target_file, 6)
        ref_other_check = location_reference(other_file, 4)
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,?)",
            [
                (1, ref_val, 1, 1),
                (2, ref_read, 1, 4),
                (3, ref_check, 1, 5),
                (4, ref_call, 1, 6),
                (5, ref_other_check, 2, 4),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,source_loc_id,body) "
            "VALUES (?,?,?,?,?,?,?)",
            [
                (
                    "module:probe.target",
                    "probe.target",
                    "module",
                    "system",
                    target_file,
                    None,
                    "{}",
                ),
                ("module:probe.other", "probe.other", "module", "system", other_file, None, "{}"),
                (
                    "definition:t_validate",
                    "probe.target.validate",
                    "function",
                    "module:probe.target",
                    target_file,
                    1,
                    json.dumps({"module": "probe.target", "display_name": "validate"}),
                ),
                (
                    "definition:t_read",
                    "probe.target.read",
                    "function",
                    "module:probe.target",
                    target_file,
                    2,
                    json.dumps({"module": "probe.target", "display_name": "read"}),
                ),
                (
                    "definition:t_check",
                    "probe.target.read.check",
                    "function",
                    "definition:t_read",
                    target_file,
                    3,
                    json.dumps({"module": "probe.target", "display_name": "check"}),
                ),
                (
                    "definition:o_check",
                    "probe.other.check",
                    "function",
                    "module:probe.other",
                    other_file,
                    5,
                    json.dumps({"module": "probe.other", "display_name": "check"}),
                ),
            ],
        )

    def fake_callers(element: str, _page: Path, _cursor: str, _retry: bool) -> dict[str, object]:
        items = (
            [
                {
                    "relation": "rel:nested",
                    "caller": "definition:t_check",
                    "caller_name": "probe.target.read.check",
                    "on_page": True,
                    "path": target_file,
                    "line": 6,
                    "resolution": "resolved",
                    "detail": None,
                    "text": "return validate(value)",
                    "text_cut": False,
                }
            ]
            if element == "definition:t_validate"
            else []
        )
        return {
            "index_state": "complete",
            "error": None,
            "checked_at": "2027-01-01T12:00:00Z",
            "index": "idx-1",
            "reason": None,
            "items": items,
            "total": len(items),
            "next_cursor": None,
            "gaps": [],
            "limitations": [],
            "limitations_total": 0,
        }

    with StudioServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        server.state.callers = fake_callers
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=1280, height=700) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.getElementById('search') !== null", 30)
                _select_search(page, "validate", "probe.target.validate", "validate")
                _open_callers(page)
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-callers button')]"
                    ".find(b => b.textContent === 'Select probe.target.read.check').click()"
                )
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'check'", 20
                )
                details = str(
                    page.evaluate("document.querySelector('#selection-details').innerText")
                )
                assert "Back to validate" in details, details
                assert "def check():" in details, details
                assert "probe/other.py" not in details, details
                page.evaluate(
                    "[...document.querySelectorAll('#selection-details button')]"
                    ".find(b => b.textContent === 'Back to validate').click()"
                )
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'validate'",
                    20,
                )
                page.wait("document.querySelector('.inspector-callers')?.open === true", 20)
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.usefixtures("release_core")
def test_source_comparison_keeps_nested_and_namesake_callers_separate(tmp_path: Path) -> None:
    root = _project(tmp_path / "probe", PROBE_FILES)
    with (
        _studio(root, tmp_path / "cache") as port,
        browser(tmp_path / "profile", width=1600, height=900) as page,
    ):
        page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
        page.wait("document.getElementById('search') !== null", 30)
        _select_search(page, "validate", "probe.target.validate", "validate")
        page.evaluate(
            "[...document.querySelectorAll('#selection-details button')]"
            ".find(b => b.textContent === 'Compare with another location').click()"
        )
        page.wait(
            "document.querySelector('#selection-details').innerText"
            ".includes('Location A is pinned')",
            20,
        )
        _select_search(page, "validate", "probe.other.validate", "validate")
        page.wait("document.querySelector('.source-comparison') !== null", 20)
        _open_callers(page, "[data-location='A']")
        _open_callers(page, "[data-location='B']")

        left = str(page.evaluate("document.querySelector('[data-location=\"A\"]').innerText"))
        right = str(page.evaluate("document.querySelector('[data-location=\"B\"]').innerText"))
        assert "probe.target.read.check" in left and "Enclosing: probe.target.read" in left, left
        assert "probe.target.decorated" in left and "Open probe/target.py:6" in left, left
        assert "probe.other.check" not in left, left
        assert "Select probe.other.check" in right and "probe/other.py:5" in right, right
        assert "probe.target.read.check" not in right and "probe.target.decorated" not in right, (
            right
        )

        page.evaluate(
            "[...document.querySelectorAll('[data-location=\"A\"] button')]"
            ".find(b => b.textContent === 'Open probe/target.py:6').click()"
        )
        marked_sel = '[data-location="A"] .inspector-callers .source .marked'
        page.wait(f"document.querySelector({json.dumps(marked_sel)}) !== null", 20)
        marked = str(page.evaluate(f"document.querySelector({json.dumps(marked_sel)}).textContent"))
        assert marked.startswith("6: ") and "validate(value)" in marked, marked
