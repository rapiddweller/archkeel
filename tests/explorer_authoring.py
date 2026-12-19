# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test support: drive the Studio contract editor in a real browser (real Core, real Writer)."""

from __future__ import annotations

import json
import subprocess
import threading
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from pathlib import Path

from explorer_support import Browser, browser
from studio_dataset import READY

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish.current_store import check_store_identity
from archkeel.explorer.snapshot.runs import attach_rescan
from archkeel.explorer.snapshot.store import SnapshotIdentity

SET = (
    "((id, value) => { const e = document.getElementById(id);"
    " const proto = e.tagName === 'SELECT' ? HTMLSelectElement.prototype"
    " : e.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;"
    " Object.getOwnPropertyDescriptor(proto, 'value').set.call(e, value);"
    " const kind = e.tagName === 'SELECT' ? 'change' : 'input';"
    " e.dispatchEvent(new Event(kind, { bubbles: true })); })"
)


class Editor:
    """One open Studio page: fill a field, press a button, read a text."""

    def __init__(self, page: Browser) -> None:
        self.page = page

    def fill(self, field: str, value: str) -> None:
        self.page.evaluate(f"{SET}({json.dumps(field)}, {json.dumps(value)})")

    def press(self, button: str) -> None:
        self.page.evaluate(f"document.getElementById({json.dumps(button)}).click()")

    def text(self, element: str) -> str:
        return str(
            self.page.evaluate(f"document.getElementById({json.dumps(element)})?.innerText ?? ''")
        )

    def content(self, element: str) -> str:
        """The text of an element in a closed panel (a closed panel has no innerText)."""
        script = f"document.getElementById({json.dumps(element)})?.textContent ?? ''"
        return str(self.page.evaluate(script))

    def choose_many(self, field: str, values: list[str]) -> None:
        """Select the options of a multiple select."""
        self.page.evaluate(
            f"(() => {{ const e = document.getElementById({json.dumps(field)});"
            f" for (const o of e.options) o.selected = {json.dumps(values)}.includes(o.value);"
            " e.dispatchEvent(new Event('change', { bubbles: true })); })()"
        )

    def refusal_kind(self) -> str:
        return str(self.page.evaluate("document.getElementById('ce-refusal')?.dataset.kind"))

    def tab(self, name: str) -> None:
        self.press(f"studio-tab-{name}")

    def wait(self, expression: str, timeout: float = 30.0) -> None:
        self.page.wait(expression, timeout)

    def pending(self) -> str:
        return self.text("ce-pending")

    def save(self) -> None:
        # A click on a disabled button is lost: wait until the staged edit has enabled Save.
        self.wait("document.getElementById('ce-save')?.disabled === false")
        self.press("ce-save")
        self.wait(
            "document.getElementById('ce-pending')?.innerText.startsWith('0 pending')"
            " || document.getElementById('ce-refusal') !== null"
        )
        # A saved edit scans the saved revision again: wait until the new views are in.
        self.wait("document.getElementById('ce-rescan')?.dataset.phase !== 'running'")
        self.wait("document.getElementById('contract-edit') !== null")


@contextmanager
def studio_editor(
    scan,
    core: Path,
    profile: Path,
    core_of: Callable[[], Path] | None = None,
    gate: threading.Event | None = None,
    after_scan: threading.Event | None = None,
    scanned: threading.Event | None = None,
    collect: Callable[[ExitStack], tuple[Path, SnapshotIdentity]] | None = None,
) -> Iterator[Editor]:
    """Serve the snapshot with the one Writer, open Studio and the Edit tab."""

    def fingerprint() -> SnapshotIdentity | None:
        store = check_store_identity(server.snapshot, scan.root, core)
        return None if store is None else store.identity()

    server = _ExplorerServer(
        scan.snapshot,
        scan.root,
        0,
        fingerprint=fingerprint if collect is not None else scan.fingerprint,
        core=core_of or (lambda: core),
    )
    later = ExitStack()

    def held(lease: ExitStack):
        """The scan of the saved tree, as `archkeel explore` publishes it; a test can hold it."""
        if gate is not None:
            assert gate.wait(60), "the test never released the scan"
        done = scan.rescan(lease)
        if scanned is not None:
            scanned.set()
        if after_scan is not None:
            # The Core has evaluated; the test changes the Contract before the result is served.
            after_scan.wait(60)
        return done

    if scan.rescan:
        attach_rescan(server, held, later, collect=collect)
    with later, server, ThreadPoolExecutor() as pool, browser(profile) as page:
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, 60)
            editor = Editor(page)
            editor.tab("edit")
            editor.wait("document.getElementById('contract-edit') !== null")
            yield editor
        finally:
            server.shutdown()
            running.result(timeout=5)


def git_diff_files(root: Path) -> list[str]:
    """The files of the tree that differ from the commit: the persisted result of the edits."""
    out = subprocess.run(
        ["git", "-C", str(root), "diff", "--name-only"], capture_output=True, text=True, check=True
    )
    return sorted(out.stdout.split())


def git_diff(root: Path) -> str:
    return subprocess.run(
        ["git", "-C", str(root), "diff"], capture_output=True, text=True, check=True
    ).stdout
