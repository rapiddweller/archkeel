# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Wave 4 (#3349): integrated Explorer acceptance across Python, TypeScript, and Rust."""

from __future__ import annotations

import json
import os
import sqlite3
import subprocess
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any
from urllib.parse import urlencode

import pytest
from explorer_support import Browser, browser
from studio_dataset import _new_studio_store, open_studio, studio
from test_verdict_after_draft import ROOT, _api, _project, _studio

from archkeel.explorer.records.rows import record_key

pytestmark = pytest.mark.usefixtures("studio_assets")

MIXED_PYTHON_SERVICE = (
    "from enum import Enum\n"
    "\n"
    "from core.util import normalize\n"
    "\n"
    "\n"
    "class OrderStatus(Enum):\n"
    "    OPEN = 'open'\n"
    "    CLOSED = 'closed'\n"
    "\n"
    "\n"
    "def validate(value: str) -> bool:\n"
    "    return bool(normalize(value))\n"
    "\n"
    "\n"
    "class OrderService:\n"
    "    def process(self, value: str) -> bool:\n"
    "        return validate(value)\n"
    "\n"
    "\n"
    "def read(value: str) -> bool:\n"
    "    def check() -> bool:\n"
    "        return validate(value)\n"
    "\n"
    "    return check()\n"
    "\n"
    "\n"
    "def entry() -> bool:\n"
    "    return validate('ok')\n"
)

MIXED_PYTHON_UTIL = "def normalize(value: str) -> str:\n    return value.strip()\n"

MIXED_TS_CART = (
    'import { total } from "./price.js";\n'
    "\n"
    "class Base {\n"
    "  run() {}\n"
    "}\n"
    "class Child extends Base {\n"
    "  override run() {}\n"
    "}\n"
    "export function invoke(x: Base) {\n"
    "  x.run();\n"
    "}\n"
    "export function checkout(n: number) {\n"
    "  return total(n);\n"
    "}\n"
)

MIXED_TS_PRICE = "export function total(n: number) {\n  return n;\n}\n"

MIXED_RUST_LIB = (
    "pub enum Mode {\n"
    "    Fast,\n"
    "    Safe,\n"
    "}\n"
    "\n"
    "pub struct Engine;\n"
    "\n"
    "impl Engine {\n"
    "    pub fn compute(&self, mode: Mode) -> u32 {\n"
    "        match mode {\n"
    "            Mode::Fast => helper(),\n"
    "            Mode::Safe => helper(),\n"
    "        }\n"
    "    }\n"
    "}\n"
    "\n"
    "pub fn helper() -> u32 {\n"
    "    42\n"
    "}\n"
    "\n"
    "pub fn run() -> u32 {\n"
    "    helper()\n"
    "}\n"
)

MIXED_REPO: dict[str, str] = {
    "pyproject.toml": (
        '[project]\nname = "mixed-demo"\nversion = "1.0.0"\nrequires-python = ">=3.11"\n'
    ),
    "package.json": '{"name": "mixed-demo"}\n',
    "tsconfig.json": '{"compilerOptions": {"module": "esnext"}, "include": ["core/*.ts"]}\n',
    "Cargo.toml": (
        '[package]\nname = "mixed-engine"\nversion = "0.1.0"\nedition = "2021"\n\n'
        '[lib]\npath = "src/lib.rs"\n'
    ),
    "core/__init__.py": "",
    "core/service.py": MIXED_PYTHON_SERVICE,
    "core/util.py": MIXED_PYTHON_UTIL,
    "core/cart.ts": MIXED_TS_CART,
    "core/price.ts": MIXED_TS_PRICE,
    "src/lib.rs": MIXED_RUST_LIB,
}


def _part_contract(
    part_id: str, language: str, roots: list[str], extra_scan: dict[str, Any] | None = None
) -> str:
    scan: dict[str, Any] = {"language": language, "roots": roots, "namespace": part_id}
    if extra_scan:
        scan.update(extra_scan)
    return (
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": part_id,
                "responsibilities": [f"{language} part."],
                "scan": scan,
            },
            indent=2,
        )
        + "\n"
    )


# Multi-part contract layout so `--system` verifies all three languages instead of falling back
# to discovery because one directory holds three ambiguous project manifests.
MIXED_SYSTEM: dict[str, str] = {
    ".archkeel.json": json.dumps(
        {
            "schema": "archkeel-contract-6",
            "id": "mixed-demo",
            "responsibilities": ["Combine Python, TypeScript, and Rust parts."],
            "scan": {
                "exclude": ["target", "node_modules", ".venv"],
            },
            "rules": [
                {
                    "kind": "no_component_cycles",
                    "id": "CYCLES",
                    "rationale": "Keep components acyclic.",
                    "provenance": ["README.md"],
                    "decided_by": "agent",
                }
            ],
        },
        indent=2,
    )
    + "\n",
    "README.md": "# Mixed demo\n",
    "py/.archkeel.json": _part_contract("py", "python", ["py"]),
    "py/pyproject.toml": MIXED_REPO["pyproject.toml"],
    "py/core/__init__.py": "",
    "py/core/service.py": MIXED_PYTHON_SERVICE,
    "py/core/util.py": MIXED_PYTHON_UTIL,
    "ts/.archkeel.json": _part_contract(
        "ts", "typescript", ["ts/core"], {"tsconfig": "ts/tsconfig.json"}
    ),
    "ts/package.json": MIXED_REPO["package.json"],
    "ts/tsconfig.json": MIXED_REPO["tsconfig.json"],
    "ts/core/cart.ts": MIXED_TS_CART,
    "ts/core/price.ts": MIXED_TS_PRICE,
    "rs/.archkeel.json": _part_contract("rs", "rust", ["rs"]),
    "rs/Cargo.toml": MIXED_REPO["Cargo.toml"],
    "rs/src/lib.rs": MIXED_RUST_LIB,
}


@contextmanager
def _studio_system(root: Path, cache: Path) -> Iterator[int]:
    env = {**os.environ, "PYTHONPATH": str(ROOT / "src"), "XDG_CACHE_HOME": str(cache)}
    process = subprocess.Popen(
        [sys.executable, "-m", "archkeel.cli", "studio", "--root", str(root)]
        + ["--system", "--no-open", "--port", "0", "--json"],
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


def _pointer_click(page: Browser, selector: str) -> None:
    """Click the center of `selector` with real CDP mouse events after layout settles."""
    try:
        point = page.wait(
            f"""(() => {{
                const el = document.querySelector({json.dumps(selector)});
                if (!el) return false;
                el.scrollIntoView({{ block: 'center', inline: 'center' }});
                const r = el.getBoundingClientRect();
                if (r.width === 0 || r.height === 0) return false;
                const x = r.x + r.width / 2, y = r.y + r.height / 2;
                const key = `${{Math.round(x)}},${{Math.round(y)}}`;
                const stable = window.__akAcceptPt?.[0] === {json.dumps(selector)}
                    && window.__akAcceptPt?.[1] === key;
                window.__akAcceptPt = [{json.dumps(selector)}, key];
                const top = document.elementFromPoint(x, y);
                return stable && (el === top || el.contains(top)) && {{ x, y }};
            }})()""",
            timeout=15,
        )
    except Exception as exc:
        diag = page.evaluate(
            f"""(() => {{
                const el = document.querySelector({json.dumps(selector)});
                if (!el) return {{ missing: true }};
                const r = el.getBoundingClientRect();
                const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
                return {{
                    rect: r.toJSON(),
                    topTag: top?.tagName,
                    topClass: top?.className,
                    topText: top?.innerText?.slice(0, 60),
                    same: el === top,
                    contains: el.contains(top),
                    detailsOpen: el.closest('details')?.open,
                }};
            }})()"""
        )
        raise AssertionError(f"pointer_click failed for {selector}: {diag}") from exc
    for event_type in ("mousePressed", "mouseReleased"):
        page.send("Input.dispatchMouseEvent", type=event_type, button="left", clickCount=1, **point)


def _press_key(page: Browser, key: str, code: str, key_code: int) -> None:
    text = "\r" if key == "Enter" else ""
    page.send(
        "Input.dispatchKeyEvent",
        type="keyDown",
        key=key,
        code=code,
        text=text,
        unmodifiedText=text,
        windowsVirtualKeyCode=key_code,
    )
    page.send(
        "Input.dispatchKeyEvent", type="keyUp", key=key, code=code, windowsVirtualKeyCode=key_code
    )


def _wait_callers(port: int, element: str, direction: str = "in") -> dict[str, Any]:
    query = "/api/v1/callers?" + urlencode({"element": element, "direction": direction})
    end = time.monotonic() + 60
    while True:
        status, answer = _api(port, "GET", query)
        assert status == 200, answer
        if answer["index_state"] != "building":
            return dict(answer)
        assert time.monotonic() < end, answer
        time.sleep(0.05)


def _item_path(item: dict[str, object]) -> str:
    if item.get("path"):
        return str(item["path"])
    evidence = item.get("declaration_evidence")
    if isinstance(evidence, list) and evidence and isinstance(evidence[0], dict):
        return str(evidence[0].get("path") or "")
    return ""


def _find_element(port: int, text: str, path_part: str) -> dict[str, Any]:
    status, answer = _api(port, "GET", "/api/v1/search?" + urlencode({"text": text, "limit": 25}))
    assert status == 200, answer
    matches: list[dict[str, Any]] = [
        item
        for item in answer["items"]
        if str(item.get("name", "")).endswith(text) and path_part in _item_path(item)
    ]
    assert matches, f"No element {text!r} under {path_part!r}: {answer['items']}"
    return matches[0]


def _search_and_select(page: Browser, query: str, match: str, heading: str) -> None:
    page.evaluate(
        "(() => { const input = document.getElementById('search');"
        f" input.value = {json.dumps(query)};"
        " document.getElementById('search-form').requestSubmit(); })()"
    )
    row = (
        "[...document.querySelectorAll('.studio-search-results li')]"
        f".find(li => li.textContent.includes({json.dumps(match)}))"
    )
    page.wait(f"{row} !== undefined", 20)
    page.evaluate(f"{row}.querySelector('button').click()")
    page.wait(
        f"document.querySelector('#selection-details h2')?.textContent === {json.dumps(heading)}",
        20,
    )


def _part_sections(page: Browser) -> list[dict[str, Any]]:
    raw = page.evaluate(
        "[...document.querySelectorAll('.ak-folder-part')].map(section => ({"
        " heading: section.querySelector('h3')?.innerText || '',"
        " folders: [...section.querySelectorAll('details.ak-folder')].map(d => ({"
        "   path: d.dataset.path, open: d.open"
        " }))"
        "}))"
    )
    assert isinstance(raw, list)
    return raw


def test_folder_overview_scopes_collapses_and_flags_missing_truncated(
    tmp_path: Path, native_schema: str
) -> None:
    """#327: identical folder names toggle independently and unknown truncated is disclosed."""
    snapshot = tmp_path / "multi-part.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.execute("UPDATE verification_summary SET complete=1")
        db.executemany(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES (?,?,?)",
            [("api", "python", 2), ("web", "typescript", 2)],
        )
        rows = [
            ("api", "python", "api.core.service", "core/service.py"),
            ("api", "python", "api.core.util", "core/util.py"),
            ("web", "typescript", "web.core.cart", "core/cart.ts"),
            ("web", "typescript", "web.core.price", "core/price.ts"),
        ]
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
            "VALUES (?,?,'module','system',?,?,?,'unknown','{}')",
            [
                (record_key("module", name, part), name, part, lang, path)
                for part, lang, name, path in rows
            ],
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        # Switch to Folders view.
        page.wait(
            "!![...document.querySelectorAll('.ak-scope-views button')]"
            ".find(b => b.innerText === 'Folders')"
        )
        page.evaluate(
            "[...document.querySelectorAll('.ak-scope-views button')]"
            ".find(b => b.innerText === 'Folders').click()"
        )
        page.wait("document.querySelectorAll('.ak-folder-part').length === 2")

        # Both Python and TypeScript have a top-level `core` folder, initially open.
        sections = _part_sections(page)
        assert len(sections) == 2
        py_idx = next(i for i, s in enumerate(sections) if "Python" in str(s["heading"]))
        ts_idx = next(i for i, s in enumerate(sections) if "TypeScript" in str(s["heading"]))
        assert sections[py_idx]["folders"] == [{"path": "core", "open": True}]
        assert sections[ts_idx]["folders"] == [{"path": "core", "open": True}]

        # Collapsing Python's `core/` MUST NOT collapse TypeScript's `core/`.
        py_summary = (
            f".ak-folder-part:nth-of-type({py_idx + 1})"
            " details.ak-folder[data-path='core'] > summary"
        )
        _pointer_click(page, py_summary)
        page.wait(
            f'!document.querySelector(".ak-folder-part:nth-of-type({py_idx + 1})'
            " details.ak-folder[data-path='core']\").open"
        )
        after = _part_sections(page)
        assert after[py_idx]["folders"] == [{"path": "core", "open": False}]
        assert after[ts_idx]["folders"] == [{"path": "core", "open": True}]

        # Keyboard Enter re-opens Python's `core/` without touching TypeScript.
        page.evaluate(f"document.querySelector({json.dumps(py_summary)}).focus()")
        _press_key(page, "Enter", "Enter", 13)
        page.wait(
            f'document.querySelector(".ak-folder-part:nth-of-type({py_idx + 1})'
            " details.ak-folder[data-path='core']\").open"
        )
        assert _part_sections(page)[ts_idx]["folders"] == [{"path": "core", "open": True}]

        # FolderOverview and DiscoveryOverview (Diagram view, StructureInventory.tsx) agree on
        # missing coverage.truncated metadata.
        header = str(page.evaluate("document.querySelector('.ak-folders header').innerText"))
        assert "Coverage unknown" in header, header
        assert "Incomplete scope" not in header, header

        page.evaluate(
            "[...document.querySelectorAll('.ak-scope-views button')]"
            ".find(b => b.innerText === 'Diagram').click()"
        )
        page.wait("document.querySelector('.ak-discovery header') !== null", 10)
        discovery_header = str(
            page.evaluate("document.querySelector('.ak-discovery header').innerText")
        )
        assert "Coverage unknown" in discovery_header, discovery_header
        assert "Incomplete scope" not in discovery_header, discovery_header


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_mixed_language_discovery_acceptance(tmp_path: Path) -> None:
    """End-to-end acceptance: mixed Python + TypeScript + Rust without a contract."""
    root = _project(tmp_path / "mixed", MIXED_REPO)
    with _studio(root, tmp_path / "cache") as port:
        overview_status, overview = _api(port, "GET", "/api/v1/overview?limit=50")
        assert overview_status == 200, overview
        langs = {item.get("language") for item in overview["items"] if item.get("language")}
        assert {"python", "typescript", "rust"} <= langs, (langs, overview["items"])

        # Backend caller evidence checks: Python incoming (#3352), TS outgoing (#3354).
        validate_el = _find_element(port, "validate", "core/service.py")
        entry_el = _find_element(port, "entry", "core/service.py")
        invoke_el = _find_element(port, "invoke", "core/cart.ts")
        helper_el = _find_element(port, "helper", "src/lib.rs")
        assert helper_el["language"] == "rust", helper_el

        py_in = _wait_callers(port, str(validate_el["id"]), direction="in")
        assert py_in["index_state"] == "complete", py_in
        caller_names = {site["caller_name"] for site in py_in["items"]}
        assert any("entry" in name for name in caller_names), caller_names
        assert any("check" in name for name in caller_names), caller_names

        py_direct = _wait_callers(port, str(entry_el["id"]), direction="out")
        assert py_direct["index_state"] == "complete", py_direct
        assert py_direct["counts"]["direct"] >= 1, py_direct
        assert py_direct["counts"]["candidate"] == 0, py_direct

        ts_out = _wait_callers(port, str(invoke_el["id"]), direction="out")
        assert ts_out["index_state"] == "complete", ts_out
        assert ts_out["counts"]["candidate"] >= 1, ts_out
        assert ts_out["counts"]["direct"] == 0, ts_out

        # Rust incoming/outgoing caller checks.
        rs_in = _wait_callers(port, str(helper_el["id"]), direction="in")
        assert rs_in["index_state"] == "complete", rs_in
        rs_caller_names = {site["caller_name"] for site in rs_in["items"]}
        assert any("run" in name for name in rs_caller_names), rs_caller_names
        assert any("Engine.compute" in name for name in rs_caller_names), rs_caller_names
        run_el = _find_element(port, "run", "src/lib.rs")
        rs_out = _wait_callers(port, str(run_el["id"]), direction="out")
        assert rs_out["index_state"] == "complete", rs_out
        assert rs_out["counts"]["direct"] == 1, rs_out
        assert rs_out["counts"]["candidate"] == 0, rs_out

        with browser(tmp_path / "profile") as page:
            page.send(
                "Emulation.setDeviceMetricsOverride",
                width=1280,
                height=760,
                deviceScaleFactor=1,
                mobile=False,
            )
            page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
            page.wait("document.getElementById('search') !== null", 30)

            # 1. Folders view: language separation + independent `core/` collapse + controls.
            folders_btn = (
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Folders')"
            )
            page.wait(f"!!{folders_btn}", 20)
            page.evaluate(f"{folders_btn}.click()")
            page.wait("document.querySelectorAll('.ak-folder-part').length >= 3", 20)
            sections = _part_sections(page)
            headings = " | ".join(str(s["heading"]) for s in sections)
            assert "Python" in headings and "TypeScript" in headings and "Rust" in headings, (
                headings
            )

            py_idx = next(i for i, s in enumerate(sections) if "Python" in str(s["heading"]))
            ts_idx = next(i for i, s in enumerate(sections) if "TypeScript" in str(s["heading"]))
            py_core = (
                f".ak-folder-part:nth-of-type({py_idx + 1})"
                " details.ak-folder[data-path='core'] > summary"
            )
            _pointer_click(page, py_core)
            page.wait(
                f'!document.querySelector(".ak-folder-part:nth-of-type({py_idx + 1})'
                " details.ak-folder[data-path='core']\").open"
            )
            assert _part_sections(page)[ts_idx]["folders"][0]["open"] is True
            _pointer_click(page, py_core)
            page.wait(
                f'document.querySelector(".ak-folder-part:nth-of-type({py_idx + 1})'
                " details.ak-folder[data-path='core']\").open"
            )

            # Language filter, sort, measure, and zoom controls work.
            py_core_tiles = (
                f"[...document.querySelectorAll('.ak-folder-part:nth-of-type({py_idx + 1})"
                " .ak-folder-tile')]"
            )
            py_order_before = page.evaluate(f"{py_core_tiles}.map(el => el.title)")
            assert isinstance(py_order_before, list) and len(py_order_before) >= 3, py_order_before
            service_before = str(
                page.evaluate(
                    "document.querySelector(\".ak-folder-tile[title='core/service.py']\").innerText"
                )
            )
            assert "line" in service_before, service_before

            page.evaluate("""(() => {
                const lang = document.querySelector('select[aria-label="Filter by language"]');
                lang.value = 'python';
                lang.dispatchEvent(new Event('change', { bubbles: true }));
            })()""")
            page.wait("document.querySelectorAll('.ak-folder-part').length === 1")
            page.evaluate("""(() => {
                const lang = document.querySelector('select[aria-label="Filter by language"]');
                lang.value = 'all';
                lang.dispatchEvent(new Event('change', { bubbles: true }));
                const sort = document.querySelector('select[aria-label="Sort folders and files"]');
                sort.value = 'measure';
                sort.dispatchEvent(new Event('change', { bubbles: true }));
                const measure = document.querySelector('select[aria-label="File measure"]');
                measure.value = 'imports';
                measure.dispatchEvent(new Event('change', { bubbles: true }));
            })()""")
            page.wait("document.querySelectorAll('.ak-folder-part').length >= 3")
            page.wait(
                "document.querySelector(\".ak-folder-tile[title='core/service.py']\")"
                "?.innerText.includes('2 import targets')",
                10,
            )
            py_order_after = page.evaluate(f"{py_core_tiles}.map(el => el.title)")
            assert py_order_after[0] == "core/service.py", (py_order_before, py_order_after)
            assert py_order_after != py_order_before, (py_order_before, py_order_after)

            _pointer_click(page, "button[aria-label='Zoom in folders']")
            page.wait("document.querySelector('.ak-folder-canvas')?.style.fontSize === '115%'", 10)
            assert (
                page.evaluate(
                    "document.querySelector(\"button[aria-label='Reset folder zoom']\").innerText"
                )
                == "115%"
            )
            _pointer_click(page, "button[aria-label='Zoom out folders']")
            _pointer_click(page, "button[aria-label='Zoom out folders']")
            page.wait("document.querySelector('.ak-folder-canvas')?.style.fontSize === '90%'", 10)
            _pointer_click(page, "button[aria-label='Reset folder zoom']")
            page.wait("document.querySelector('.ak-folder-canvas')?.style.fontSize === '100%'", 10)

            # 2. Existing Diagram & Cards views remain available and functional.
            page.evaluate(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Diagram').click()"
            )
            page.wait(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Diagram')?.getAttribute('aria-pressed') === 'true'"
            )
            page.evaluate(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Cards').click()"
            )
            page.wait(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Cards')?.getAttribute('aria-pressed') === 'true'"
            )
            page.evaluate("history.back()")
            page.wait(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Diagram')?.getAttribute('aria-pressed') === 'true'"
            )
            page.evaluate("history.back()")
            page.wait(
                "[...document.querySelectorAll('.ak-scope-views button')]"
                ".find(b => b.innerText === 'Folders')?.getAttribute('aria-pressed') === 'true'"
            )
            page.wait("document.querySelectorAll('.ak-folder-part').length >= 3")

            # 3. File -> class / function / method / enum navigation.
            _pointer_click(page, ".ak-folder-tile[title='core/service.py']")
            page.wait("document.querySelector('#selection-details')?.innerText.includes('service')")
            page.wait("document.querySelector('.ak-folder-selected')?.innerText === 'Selected'")
            _pointer_click(page, "button[aria-label='Open members of service.py']")
            page.wait(
                "document.querySelector('.ak-inventory')?.innerText.includes('OrderService')", 20
            )
            inventory_text = str(page.evaluate("document.querySelector('.ak-inventory').innerText"))
            assert "OrderStatus" in inventory_text and "validate" in inventory_text, inventory_text

            # 4. CallMap: incoming Python sites, 85% zoom actually shrinks, layered Escape.
            _search_and_select(page, "validate", "core.service.validate", "validate")
            _pointer_click(page, "#selection-details .open-call-map")
            panel = "document.querySelector('dialog.call-map[open]')"
            page.wait(f"{panel}?.innerText.includes('validate')", 20)
            page.wait(f"{panel}.querySelectorAll('.call-in button').length >= 1", 30)

            width_100 = float(
                page.evaluate(
                    "document.querySelector('.call-canvas-inner').getBoundingClientRect().width"
                )
            )
            _pointer_click(page, "dialog.call-map button[aria-label='Zoom out call map']")
            page.wait("document.querySelector('.call-canvas')?.dataset.zoom === '85'", 10)
            width_85 = float(
                page.wait(
                    "(() => { const w = document.querySelector('.call-canvas-inner')"
                    f".getBoundingClientRect().width; return w < {width_100} ? w : false; }})()",
                    10,
                )
            )
            assert width_85 < width_100, (width_85, width_100)

            _pointer_click(page, "dialog.call-map button[aria-label='Zoom in call map']")
            _pointer_click(page, "dialog.call-map button[aria-label='Zoom in call map']")
            page.wait("document.querySelector('.call-canvas')?.dataset.zoom === '115'", 10)
            width_115 = float(
                page.wait(
                    "(() => { const w = document.querySelector('.call-canvas-inner')"
                    f".getBoundingClientRect().width; return w > {width_100} ? w : false; }})()",
                    10,
                )
            )
            assert width_115 > width_100, (width_115, width_100)

            # Layered Escape: close View source first, then CallMap; inspector stays open.
            _pointer_click(page, "dialog.call-map .call-focus-top button")
            page.wait(f"{panel}?.innerText.includes('Hide source')", 10)
            _press_key(page, "Escape", "Escape", 27)
            page.wait(f"!!{panel} && {panel}.innerText.includes('View source')", 10)
            _press_key(page, "Escape", "Escape", 27)
            page.wait(f"!{panel}", 10)
            assert page.evaluate("!!document.querySelector('#selection-details')")

            # 5. Outgoing candidate vs direct Resolved in UI.
            _search_and_select(page, "invoke", "invoke", "invoke")
            outgoing = "document.querySelector('.inspector-outgoing-calls')"
            page.wait(f"{outgoing} !== null", 20)
            page.evaluate(f"{outgoing}.querySelector('summary').click()")
            page.wait(f"{outgoing}.innerText.includes('Candidate')", 40)
            invoke_text = str(page.evaluate(f"{outgoing}.innerText"))
            assert "Resolved: 0" in invoke_text, invoke_text

            # 5b. Rust member drill-down and incoming callers in CallMap.
            _search_and_select(page, "helper", "mixed_engine.mixed_engine.helper", "helper")
            _pointer_click(page, "#selection-details .open-call-map")
            page.wait(f"{panel}?.innerText.includes('helper')", 20)
            page.wait(f"{panel}.querySelectorAll('.call-in button').length >= 2", 30)
            rs_callmap_text = str(page.evaluate(f"{panel}.innerText"))
            assert "Resolved 1" in rs_callmap_text, rs_callmap_text
            assert "Index declaration 2" in rs_callmap_text, rs_callmap_text
            rs_caller_buttons = str(
                page.evaluate(
                    f"[...{panel}.querySelectorAll('.call-in button')]"
                    ".map(b => b.innerText).join(' | ')"
                )
            )
            assert "run" in rs_caller_buttons and "compute" in rs_caller_buttons, rs_caller_buttons
            _press_key(page, "Escape", "Escape", 27)
            page.wait(f"!{panel}", 10)

            # 6. Hotspots: honest observations-only disclosure for discovery.
            _pointer_click(page, "button[aria-haspopup='dialog']")
            page.wait("document.querySelector('.review-hotspots') !== null", 20)
            page.wait(
                "document.querySelector('.hotspot-scope')?.innerText.includes('Observations only')",
                20,
            )
            _pointer_click(page, "button[data-hotspot-view='findings']")
            page.wait(
                "document.querySelector('.review-hotspots')?.innerText"
                ".includes('Discovery has no rule findings')",
                10,
            )


@pytest.mark.usefixtures("release_core", "studio_assets")
def test_mixed_language_with_contract_acceptance(tmp_path: Path) -> None:
    """End-to-end acceptance: mixed Python + TypeScript + Rust WITH a contract (--system)."""
    root = _project(tmp_path / "mixed-contract", MIXED_SYSTEM)
    with _studio_system(root, tmp_path / "cache") as port:
        overview_status, overview = _api(port, "GET", "/api/v1/overview?limit=50")
        assert overview_status == 200, overview
        assert overview["artifact"]["kind"] == "verification", overview["artifact"]
        assert not overview.get("no_verdict_reason"), overview
        langs = {item.get("language") for item in overview["items"] if item.get("language")}
        assert {"python", "typescript", "rust"} <= langs, (langs, overview["items"])

        snapshot = str(overview["snapshot"])
        contract_status, contract_review = _api(
            port,
            "GET",
            "/api/v1/engineering_review?"
            + urlencode({"snapshot": snapshot, "view": "contract", "limit": 25}),
        )
        assert contract_status == 200, contract_review
        assert contract_review["verification_mode"] == "verification", contract_review
        rule_ids = {item.get("rule") for item in contract_review["items"]}
        assert "CYCLES" in rule_ids, contract_review

        with browser(tmp_path / "profile") as page:
            page.send(
                "Emulation.setDeviceMetricsOverride",
                width=1280,
                height=760,
                deviceScaleFactor=1,
                mobile=False,
            )
            page.send("Page.navigate", url=f"http://127.0.0.1:{port}/")
            page.wait("document.getElementById('search') !== null", 30)

            # Contract-mode Review panel opens in verification mode (no discovery fallback).
            _pointer_click(page, "button[aria-haspopup='dialog']")
            page.wait("document.querySelector('.review-hotspots') !== null", 20)
            loaded = (
                "!document.querySelector('.review-hotspots').innerText.includes('Loading hotspots')"
            )
            page.wait(loaded, 20)
            review_subtitle = str(
                page.evaluate(
                    "document.querySelector('dialog.engineering-review header small').innerText"
                )
            )
            assert review_subtitle.startswith("current · snapshot "), review_subtitle
            findings_text = str(
                page.evaluate("document.querySelector('.review-hotspots').innerText")
            )
            assert "Findings by file" in findings_text, findings_text
            assert "Discovery has no rule findings" not in findings_text, findings_text
            assert "Snapshot checks" in findings_text, findings_text
            assert "unavailable" not in findings_text.lower(), findings_text

            _pointer_click(page, "button[data-hotspot-view='coupling']")
            page.wait(
                "document.querySelector('.review-hotspots h2')?.innerText"
                " === 'Import targets by module'",
                20,
            )
            page.wait(
                "document.querySelectorAll('.review-hotspots .hotspot-list button').length >= 2",
                20,
            )
            coupling_text = str(
                page.evaluate("document.querySelector('.review-hotspots').innerText")
            )
            assert "unavailable" not in coupling_text.lower(), coupling_text
            assert "service.py" in coupling_text and "cart.ts" in coupling_text, coupling_text

            _pointer_click(page, "button[data-review-tab='Contract']")
            page.wait(
                "document.querySelector('dialog.engineering-review')?.innerText.includes('CYCLES')",
                20,
            )
