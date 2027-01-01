# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Discovery keeps all modules reachable across inventory pages."""

from pathlib import Path

from studio_dataset import open_studio, studio, two_folder_snapshot


def test_folders_preserve_module_identity_and_history(tmp_path: Path, native_schema: str) -> None:
    snapshot = two_folder_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        buttons = "[...document.querySelectorAll('.ak-scope-views button')]"
        toggle = f"{buttons}.find(b => b.innerText === 'Folders')"
        page.wait(f"!!{toggle}")
        page.evaluate(f"{toggle}.click()")
        files = "document.querySelectorAll('.ak-folder-tile')"
        page.wait(f"{files}.length === 205")
        assert page.evaluate(f"new Set(Array.from({files}, b => b.dataset.id)).size") == 205
        page.evaluate("document.querySelector('.ak-folders input').focus()")
        page.send("Input.insertText", text="db/m203.py")
        page.wait(f"{files}.length === 1")
        assert page.evaluate(f"{files}[0].title") == "db/m203.py"
        page.evaluate(f"{files}[0].click()")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('m203')")
        page.wait(f"{files}[0].getAttribute('aria-pressed') === 'true'")
        page.evaluate("history.back()")
        page.wait("!document.querySelector('.ak-folder-tile[aria-pressed=true]')")
        page.wait(f"{toggle}.getAttribute('aria-pressed') === 'true'")
        page.evaluate(f"{buttons}.find(b => b.innerText === 'Diagram').click()")
        page.wait("!document.querySelector('.ak-folders')")
        page.evaluate("history.back()")
        page.wait(f"{files}.length === 205")
        page.evaluate("document.querySelector('.studio-control input[type=checkbox]').click()")
        page.wait("document.querySelector('.studio-control input[type=checkbox]').checked")
        page.wait(f"{files}.length === 205")
