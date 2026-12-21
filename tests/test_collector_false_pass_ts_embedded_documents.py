# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2264, AD-4460: a page element that loads another document never gives PASS.

A same-origin document in a child navigable can write `parent.Math`; one that keeps `opener` can
write `opener.Math`. Chromium runs both. The collector does not follow that document, so each such
start tag holds the window inventory. A page that only navigates itself, or loads no document,
keeps its PASS.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from test_collector_false_pass_ts_outside_script import _page_contract
from ts_validate import _validate

CAUSE = "the HTML page loads another document that can reach its scripts"
COMMON = {
    ".archkeel.json": json.dumps(_page_contract(premise=True)),
    "src/a/a.ts": "export const a = 1;\n",
    "outside.html": '<script src="pboot.js"></script>',
    "pboot.js": "parent.Math = { max() { return 7; } };\n",
}
HELD = {
    "embed": '<embed src="../outside.html" type="text/html">',
    "embed-upper-case": "<EMBED SRC=../outside.html>",
    "frame": '<frameset><frame src="../outside.html"></frameset>',
    "iframe": '<iframe src="../outside.html"></iframe>',
    "object": '<object data="../outside.html" type="text/html"></object>',
    "portal": '<portal src="../outside.html"></portal>',
    "fencedframe": '<fencedframe src="../outside.html"></fencedframe>',
    "custom": '<x-frame src="../outside.html"></x-frame>',
    "unknown": '<foo data-src="../outside.html"></foo>',
    "customized-builtin": '<div is="x-frame"></div>',
    "a-named-target": '<a href="../outside.html" target="w">go</a>',
    "a-blank-opener": '<a href="../outside.html" target="_blank" rel="opener">go</a>',
    "area-named-target": '<map><area href="../outside.html" target="w"></map>',
    "form-named-target": '<form action="../outside.html" target="w"></form>',
    "button-formtarget": '<form><button formtarget="w">go</button></form>',
    "link-import": '<link rel="import" href="../outside.html">',
    "srcdoc": '<iframe srcdoc="&lt;p&gt;x&lt;/p&gt;"></iframe>',
    "data-url": '<embed src="data:text/html,x">',
    "fragment-in-a-frame": '<iframe src="#top"></iframe>',
}
CONTROLS = {
    "plain": "<html><body><p>Hello</p></body></html>",
    "image": '<img src="../outside.html" srcset="../a.png 2x" alt="x">',
    "media": '<video src="../v.mp4" poster="../p.png"></video><audio src="../a.mp3"></audio>',
    "stylesheet": '<link rel="stylesheet" href="../site.css"><link rel="icon" href="../f.ico">',
    "fragment": '<a href="#top">top</a>',
    "plain-link": '<a href="../outside.html">go</a>',
    "blank-link": '<a href="../outside.html" target="_blank">go</a>',
    "form": '<form action="../outside.html"><button>go</button></form>',
    "meta-refresh": '<meta http-equiv="refresh" content="0; URL=../outside.html">',
    "custom-without-url": '<x-card class="c" aria-label="card"></x-card>',
    "data-attribute": '<div data-src="../outside.html"></div>',
}


def _pages(pages: dict[str, str]) -> dict[str, str]:
    return {**COMMON, **{f"src/{name}.html": page for name, page in pages.items()}}


@pytest.mark.parametrize("name", ["embed", "frame"])
def test_the_reported_embedding_page_alone_is_not_pass(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    result = _validate(tmp_path, release_core, {**COMMON, "src/index.html": HELD[name]})
    frame = result["frame"]
    assert result["status"] == "UNKNOWN", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", frame
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame


def test_each_element_that_loads_another_document_holds_the_inventory(
    tmp_path: Path, release_core: Path
) -> None:
    result = _validate(tmp_path, release_core, _pages(HELD))
    frame = result["frame"]
    assert result["status"] == "UNKNOWN", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", frame
    holds = json.dumps(frame["scope_holds"])
    missing = [
        name for name in HELD if f"Page src/{name}.html: src/{name}.html:1: {CAUSE}" not in holds
    ]
    assert missing == [], holds


def test_a_page_without_another_document_keeps_its_pass(tmp_path: Path, release_core: Path) -> None:
    result = _validate(tmp_path, release_core, _pages(CONTROLS))
    frame = result["frame"]
    assert result["status"] == "PASS", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame
    assert CAUSE not in json.dumps(frame), frame


def test_an_embedded_scanned_page_that_loads_a_writer_still_fails(
    tmp_path: Path, release_core: Path
) -> None:
    files = {
        **COMMON,
        "src/index.html": '<embed src="inner.html" type="text/html">',
        "src/inner.html": '<script src="../pboot.js"></script>',
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert [window["file"] for window in frame["windows"]["WINDOWS-ACCEPTED"]] == ["pboot.js"]
    assert CAUSE in json.dumps(frame["scope_holds"]), frame
