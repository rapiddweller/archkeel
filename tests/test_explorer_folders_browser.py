# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Discovery folder view preserves identity, pointer reachability, keyboard use, and history."""

from __future__ import annotations

import json
from pathlib import Path

from studio_dataset import open_studio, studio, two_folder_snapshot


def _pointer_click(page, selector: str) -> None:
    """Click the center of `selector` with real CDP mouse events, proving nothing covers it."""
    point = page.wait(f"""(() => {{
        const el = document.querySelector({json.dumps(selector)});
        if (!el) return false;
        el.scrollIntoView({{ block: 'center', inline: 'center' }});
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) return false;
        const x = r.x + r.width / 2, y = r.y + r.height / 2;
        const top = document.elementFromPoint(x, y);
        return (el === top || el.contains(top)) && {{ x, y }};
    }})()""")
    for event_type in ("mousePressed", "mouseReleased"):
        page.send("Input.dispatchMouseEvent", type=event_type, button="left", clickCount=1, **point)


def _press_key(page, key: str, code: str, key_code: int) -> None:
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
        "Input.dispatchKeyEvent",
        type="keyUp",
        key=key,
        code=code,
        windowsVirtualKeyCode=key_code,
    )


def test_folders_preserve_module_identity_and_history(tmp_path: Path, native_schema: str) -> None:
    snapshot = two_folder_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.send(
            "Emulation.setDeviceMetricsOverride",
            width=1280,
            height=760,
            deviceScaleFactor=1,
            mobile=False,
        )
        buttons = "[...document.querySelectorAll('.ak-scope-views button')]"
        toggle = f"{buttons}.find(b => b.innerText === 'Folders')"
        page.wait(f"!!{toggle}")
        page.evaluate(f"{toggle}.click()")
        files = "document.querySelectorAll('.ak-folder-tile')"
        page.wait(f"{files}.length === 205")
        assert page.evaluate(f"new Set(Array.from({files}, b => b.dataset.id)).size") == 205

        # Sort and zoom controls work without losing modules.
        page.evaluate("""(() => {
            const select = document.querySelector('select[aria-label="Sort folders and files"]');
            select.value = 'name';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        })()""")
        page.wait(f"{files}.length === 205")
        _pointer_click(page, "button[aria-label='Zoom in folders']")
        page.wait("document.querySelector('.ak-folder-zoom')?.innerText.includes('115%')")

        # Filter, select via real pointer click, and verify color-independent Selected badge.
        page.evaluate("document.querySelector('.ak-folders input').focus()")
        page.send("Input.insertText", text="db/m203.py")
        page.wait(f"{files}.length === 1")
        assert page.evaluate(f"{files}[0].title") == "db/m203.py"
        _pointer_click(page, ".ak-folder-tile")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('m203')")
        page.wait(f"{files}[0].getAttribute('aria-pressed') === 'true'")
        page.wait("document.querySelector('.ak-folder-selected')?.innerText === 'Selected'")

        # With inspector ALREADY OPEN, real pointer clicks reach folders, bulk expand/collapse,
        # and files across all four viewports (1024x680, 1280x760, 1440x900, 1920x1080).
        for width, height in ((1024, 680), (1280, 760), (1440, 900), (1920, 1080)):
            page.send(
                "Emulation.setDeviceMetricsOverride",
                width=width,
                height=height,
                deviceScaleFactor=1,
                mobile=False,
            )
            page.wait("!!document.querySelector('#selection-details')")
            page.evaluate("""(() => {
                const input = document.querySelector('.ak-folders input');
                const desc = Object.getOwnPropertyDescriptor(
                    HTMLInputElement.prototype, 'value'
                );
                desc.set.call(input, '');
                input.dispatchEvent(new Event('input', { bubbles: true }));
            })()""")
            page.wait(f"{files}.length === 205")
            _pointer_click(page, "button[aria-label='Collapse all folders']")
            page.wait("!document.querySelector(\"details.ak-folder[data-path='db']\").open")
            _pointer_click(page, "button[aria-label='Expand all folders']")
            page.wait("document.querySelector(\"details.ak-folder[data-path='db']\").open")
            _pointer_click(page, "details.ak-folder[data-path='db'] > summary")
            page.wait("!document.querySelector(\"details.ak-folder[data-path='db']\").open")
            _pointer_click(page, "details.ak-folder[data-path='db'] > summary")
            page.wait("document.querySelector(\"details.ak-folder[data-path='db']\").open")
            _pointer_click(page, ".ak-folder-tile[title='db/m203.py']")
            page.wait("document.querySelector('#selection-details')?.innerText.includes('m203')")

        # Keyboard-only toggle works on a folder summary.
        page.evaluate(
            "document.querySelector(\"details.ak-folder[data-path='db'] > summary\").focus()"
        )
        _press_key(page, "Enter", "Enter", 13)
        page.wait("!document.querySelector(\"details.ak-folder[data-path='db']\").open")
        _press_key(page, "Enter", "Enter", 13)
        page.wait("document.querySelector(\"details.ak-folder[data-path='db']\").open")

        # Existing Diagram view stays reachable and browser history restores Folders.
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
