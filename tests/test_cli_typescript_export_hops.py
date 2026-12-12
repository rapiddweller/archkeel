# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The interface rule reads TypeScript exports at import level (AD-2390, AD-2260 rule 1).

A namespace import is a door to the whole export set of its module: every exported name must be
public. Symbol-level public entries are refused at contract load. A hop that the resolver cannot
read is a coverage gap, never a guess.
"""

import json
from pathlib import Path

import pytest
from test_collector_false_pass_sources import ROOT_NODE
from ts_validate import _validate
from v6_projects import rule
from v6_tree import node

pytestmark = pytest.mark.usefixtures("typescript_compiler")

USE = 'import * as ns from "../b/public";\nexport const a = ns;\n'
NAMED = 'import { visible } from "../b/public";\nexport const a = visible;\n'


def _frame(
    tmp_path: Path, release_core: Path, use: str, public: list[str], files: dict
) -> dict | None:
    """The node `b` publishes the ports in `public`. A symbol entry is refused where it is
    written (`module:name`), so the plants that list names have no verdict."""
    root = {**ROOT_NODE, "rules": [*ROOT_NODE["rules"], rule("IFACE", "interface_boundary")]}
    lib = node("b", **({"modules": public} if public else {}))
    files = {
        ".archkeel.json": json.dumps(root),
        "src/b/.archkeel.json": json.dumps(lib),
        "src/a/a.ts": use,
        **files,
    }
    result = _validate(tmp_path, release_core, files)
    if any(":" in entry for entry in public):
        text = json.dumps(result)
        assert result["exit_code"] == 2 and "frame" not in result, result
        assert next(entry for entry in public if ":" in entry) in text, result
        return None
    return result["frame"]


@pytest.mark.parametrize(
    ("public", "verdict"),
    [
        (["app.src.b.public_x2e_ts"], "PASS"),
        (["app.src.b.public_x2e_ts:visible", "app.src.b.public_x2e_ts:other"], "PASS"),
        (["app.src.b.public_x2e_ts:visible"], "FAIL"),
    ],
)
def test_a_namespace_import_needs_every_exported_name_to_be_public(
    tmp_path: Path, release_core: Path, public: list[str], verdict: str
) -> None:
    files = {"src/b/public.ts": "export const visible = 1;\nexport const other = 2;\n"}
    frame = _frame(tmp_path, release_core, USE, public, files)
    if frame is not None:
        assert frame["rules"]["IFACE"][1] == verdict, frame["explained"]


@pytest.mark.parametrize(
    ("public", "verdict"),
    [
        (["app.src.b.public_x2e_ts:visible", "app.src.b.public_x2e_ts:secret"], "PASS"),
        (["app.src.b.public_x2e_ts:visible"], "FAIL"),
    ],
)
def test_an_export_star_chain_gives_the_same_result_for_its_importer(
    tmp_path: Path, release_core: Path, public: list[str], verdict: str
) -> None:
    files = {
        "src/b/public.ts": "export * from './inner';\n",
        "src/b/inner.ts": "export const visible = 1;\nexport const secret = 2;\n",
    }
    frame = _frame(tmp_path, release_core, USE, public, files)
    if frame is not None:
        assert frame["rules"]["IFACE"][1] == verdict, frame["explained"]


@pytest.mark.parametrize(
    "public",
    [["app.src.b.public_x2e_ts:visible"], ["app.src.b.inner_x2e_ts:visible"]],
)
def test_a_named_re_export_is_decided_by_the_publication_rule(
    tmp_path: Path, release_core: Path, public: list[str]
) -> None:
    # The door is `public:visible`; a listed hop of the route (`inner:visible`) also publishes it.
    files = {
        "src/b/public.ts": "export { visible } from './inner';\n",
        "src/b/inner.ts": "export const visible = 1;\n",
    }
    frame = _frame(tmp_path, release_core, NAMED, public, files)
    if frame is not None:
        assert frame["rules"]["IFACE"][1] == "PASS", frame["explained"]


def test_a_name_that_no_hop_publishes_fails(tmp_path: Path, release_core: Path) -> None:
    files = {
        "src/b/public.ts": "export { visible } from './inner';\n",
        "src/b/inner.ts": "export const visible = 1;\n",
    }
    frame = _frame(tmp_path, release_core, NAMED, ["app.src.b.other_x2e_ts:visible"], files)
    if frame is not None:
        assert frame["rules"]["IFACE"][1] == "FAIL", frame["explained"]


def test_a_hop_that_cannot_be_read_gives_unknown_with_its_cause(
    tmp_path: Path, release_core: Path
) -> None:
    files = {
        "src/b/public.ts": "export * from 'not-installed-package';\nexport const visible = 1;\n"
    }
    frame = _frame(tmp_path, release_core, USE, ["app.src.b.public_x2e_ts"], files)
    assert frame is not None and frame["rules"]["IFACE"][1] == "UNKNOWN", frame
    assert "IFACE" in frame["explained"], frame


def test_a_runtime_export_is_an_open_window(release_core: Path, tmp_path: Path) -> None:
    source = "const choose = () => ({ value: 1 });\nexport = choose();\n"
    frame = _validate(tmp_path, release_core, {"src/a/one.ts": source})["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    window = next(window for window in windows if "Runtime export value" in window["cause"])
    sites = [frame["locations"][evidence] for evidence in window["evidence"]]
    assert any(site["path"] == "src/a/one.ts" and site["line"] == 2 for site in sites)
