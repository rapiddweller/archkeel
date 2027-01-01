# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2771: compare two source locations with their owners, operations and callers in one snapshot."""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

import pytest
from explorer_support import Browser, browser
from studio_dataset import READY
from test_explorer_review_query import node, scan_repo

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.http.server import StudioServer

pytestmark = pytest.mark.usefixtures("studio_assets")

COMPARISON = "document.querySelector('#selection-details .source-comparison')"
STRICT = "def within_limit(n: int) -> bool:\n    return n < 10\n"
INCLUSIVE = "def within_limit(n: int) -> bool:\n    return n <= 10\n"
NORMALIZE = "def normalize(text: str) -> str:\n    return text.strip().lower()\n"


def _write_repo(root: Path, alpha: str, beta: str) -> None:
    """Two owners with one module each. A runner calls both. Only alpha declares an operation."""
    for package in ("app", "app/alpha", "app/beta", "app/runner"):
        (root / "src" / package).mkdir(parents=True, exist_ok=True)
        (root / "src" / package / "__init__.py").write_text("", encoding="utf-8")
    (root / "src/app/alpha/rules.py").write_text(alpha, encoding="utf-8")
    (root / "src/app/beta/rules.py").write_text(beta, encoding="utf-8")
    name = "within_limit" if "within_limit" in alpha else "normalize"
    (root / "src/app/runner/main.py").write_text(
        f"from app.alpha.rules import {name} as first\n"
        f"from app.beta.rules import {name} as second\n\n"
        "def check_order(value):\n    return first(value)\n\n"
        "def check_import(value):\n    return second(value)\n",
        encoding="utf-8",
    )
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )
    (root / ".archkeel.json").write_text(json.dumps(node("app")), encoding="utf-8")
    operation = {"name": name, "binding": f"app.alpha.rules:{name}"}
    planned = {"name": "later", "binding": "app.alpha.rules:later", "lifecycle": "planned"}
    docs = {
        "alpha": node("alpha", provides=[{"id": "limits", "operations": [operation, planned]}]),
        "beta": node("beta"),
        "runner": node(
            "runner",
            requires=[
                {"component": "alpha", "rationale": "Check orders.", "through": [f"limits.{name}"]},
                {"component": "beta", "rationale": "Check imports.", "through": []},
            ],
        ),
    }
    for cid, doc in docs.items():
        (root / "src/app" / cid / ".archkeel.json").write_text(json.dumps(doc), encoding="utf-8")
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Test",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "Test",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    subprocess.run(["git", "init", "-q"], cwd=root, check=True, env=env)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True, env=env)
    subprocess.run(["git", "commit", "-qm", "init"], cwd=root, check=True, env=env)


def _choose(page: Browser, text: str, qualified: str) -> None:
    """Search the snapshot and select the result with the `qualified` name."""
    page.evaluate(
        "(() => { const input = document.getElementById('search');"
        f" input.value = {json.dumps(text)};"
        " document.getElementById('search-form').requestSubmit(); })()"
    )
    row = (
        "[...document.querySelectorAll('.studio-search-results li')]"
        f".find(li => li.textContent.includes({json.dumps(qualified)}))"
    )
    page.wait(f"{row} !== undefined", timeout=20)
    page.evaluate(f"{row}.querySelector('button').click()")
    page.wait(
        "document.querySelector('#selection-details h2')?.textContent === " + json.dumps(text),
        timeout=20,
    )


def _column(side: str) -> str:
    return f"{COMPARISON}.querySelector('[data-location={json.dumps(side)}]')"


def _compare(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    texts: tuple[str, str],
    check: Callable[[Browser], None],
    *,
    remove: str | None = None,
) -> None:
    root = tmp_path / "repo"
    _write_repo(root, *texts)
    snap, fingerprint = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    scanned = fingerprint()
    assert scanned is not None

    def confirm() -> None:
        current = fingerprint()
        if current is None or current[0] != scanned[0]:
            raise CoreError("the project changed after the scan")

    if remove:
        (root / remove).unlink()
    name = "within_limit" if "within_limit" in texts[0] else "normalize"
    server = StudioServer(snap, root, 0, confirm, fingerprint, lambda: release_core)
    with (
        server,
        ExitStack() as lease,
        ThreadPoolExecutor() as pool,
        browser(tmp_path / "chrome", width=1600) as page,
    ):
        project = ProjectRoot.of(root, None)
        server.state.callers = open_code_tools(project, release_core, False, None, lease).callers
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, timeout=30)
            _choose(page, name, f"app.alpha.rules.{name}")
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent === 'Compare with another location').click()"
            )
            page.wait(
                "document.querySelector('#selection-details').innerText"
                ".includes('Location A is pinned')"
            )
            _choose(page, name, f"app.beta.rules.{name}")
            page.wait(f"{COMPARISON} !== null", timeout=20)
            page.wait(
                f"![...{COMPARISON}.querySelectorAll('[role=status]')]"
                ".some(e => e.textContent.startsWith('Loading'))",
                timeout=20,
            )
            for side in ("A", "B"):
                page.evaluate(
                    f"[...{_column(side)}.querySelectorAll('details > summary')]"
                    ".find(s => s.textContent.startsWith('Observed callers')).click()"
                )
            for side in ("A", "B"):
                page.wait(
                    f"{_column(side)}.querySelector('.inspector-callers')"
                    ".textContent.includes('Checked ')",
                    timeout=60,
                )
            check(page)
            if shots := os.environ.get("ARCHKEEL_SCREENSHOTS"):
                page.screenshot(Path(shots) / f"source-comparison-{name}-{bool(remove)}.png")
        finally:
            server.shutdown()
            running.result(timeout=5)


def _text(selector: str, page: Browser) -> str:
    return str(page.evaluate(f"{selector}.textContent"))


def _assert_context(page: Browser, *, deleted: bool = False) -> tuple[str, str]:
    """Each column names its own owner and caller. A deleted file has no known caller.

    The page states no verdict on similarity.
    """
    left, right = _text(_column("A"), page), _text(_column("B"), page)
    assert "src/app/alpha/rules.py" in left and "src/app/beta/rules.py" in right
    assert "Owner component: alpha" in left and "Owner component: beta" in right
    assert "Own alpha." in left and "Own beta." in right
    assert "check_order" in left and "check_import" not in left
    assert "check_order" not in right
    gone = "Unknown: this file changed or was deleted after the snapshot. Scan again."
    assert ("check_import" in right, gone in right) == (not deleted, deleted)
    assert "Implements: limits." in left
    # A planned operation has no definition yet, so it cannot prove absence for this one.
    assert "Unknown: 1 declared operation of alpha without an observed definition." in left
    assert "No declared operation of beta binds this definition." in right
    summary = _text(COMPARISON, page)
    assert "does not prove dual authority" in summary
    for verdict in ("PASS", "FAIL", "duplicate"):
        assert verdict not in summary
    return left, right


def test_two_implementations_with_different_boundaries(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def check(page: Browser) -> None:
        left, right = _assert_context(page)
        assert "return n < 10" in left and "n <= 10" not in left
        assert "return n <= 10" in right

    _compare(tmp_path, release_core, monkeypatch, (STRICT, INCLUSIVE), check)


def test_identical_text_in_separate_contexts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def check(page: Browser) -> None:
        left, right = _assert_context(page)
        body = "return text.strip().lower()"
        assert body in left and body in right

    _compare(tmp_path, release_core, monkeypatch, (NORMALIZE, NORMALIZE), check)


def test_unavailable_source_keeps_the_owner_and_asks_for_a_scan(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def check(page: Browser) -> None:
        left, right = _assert_context(page, deleted=True)
        assert "return n < 10" in left
        assert "Unknown: Could not load source." in right
        assert "n <= 10" not in right

    _compare(
        tmp_path,
        release_core,
        monkeypatch,
        (STRICT, INCLUSIVE),
        check,
        remove="src/app/beta/rules.py",
    )


def test_a_caller_from_another_component_reads_its_own_owner(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Opening a caller keeps the map scope of beta. The owner must still come from the caller."""

    def check(page: Browser) -> None:
        _assert_context(page)
        page.wait(f"{_column('B')}.querySelector('.inspector-relation button') !== null", 20)
        page.evaluate(
            f"[...{_column('B')}.querySelectorAll('button')]"
            ".find(b => b.textContent.startsWith('Select')"
            " && b.textContent.includes('check_import'))"
            ".click()"
        )
        page.wait(
            "document.querySelector('#selection-details h2')?.textContent === 'check_import'",
            timeout=20,
        )
        page.wait(f"{COMPARISON} !== null", timeout=20)
        loading = "e => e.textContent.startsWith('Loading')"
        page.wait(f"![...{COMPARISON}.querySelectorAll('[role=status]')].some({loading})", 20)
        right = _text(_column("B"), page)
        assert "B · check_import" in right
        assert "Owner component: runner" in right and "beta" not in right
        assert "No declared operation of runner binds this definition." in right
        assert "Owner component: alpha" in _text(_column("A"), page)

    _compare(tmp_path, release_core, monkeypatch, (STRICT, INCLUSIVE), check)


def test_call_map_keeps_the_selected_definition_and_its_sites(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Two functions have the same name. Only the second caller belongs in this map."""

    def check(page: Browser) -> None:
        show = "document.querySelector('#selection-details .open-call-map')"
        assert page.evaluate(f"!!{show}"), "A function needs a call map"
        page.evaluate(f"{show}.click()")
        panel = "document.querySelector('dialog.call-map[open]')"
        page.wait(f"{panel}?.innerText.includes('check_import')", 20)
        assert "check_order" not in _text(panel, page)
        point = page.wait("""(() => {
            const button = document.querySelector("dialog.call-map .call-in button");
            if (!button) return false;
            const r = button.getBoundingClientRect();
            const x = r.x + r.width / 2, y = r.y + r.height / 2;
            return button.contains(document.elementFromPoint(x, y)) && {x, y};
        })()""")
        for kind in ("mousePressed", "mouseReleased"):
            page.send("Input.dispatchMouseEvent", type=kind, button="left", clickCount=1, **point)
        page.wait(f"{panel}?.innerText.includes('return second(value)')", 10)
        page.evaluate(f"{panel}.querySelector('[aria-label=\"Close call map\"]').click()")
        page.wait(f"!{panel}")
        _assert_context(page)

    _compare(tmp_path, release_core, monkeypatch, (STRICT, INCLUSIVE), check)
