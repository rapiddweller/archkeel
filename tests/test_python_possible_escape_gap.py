# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Every module withheld by a store `possible_escape` keeps a gap record naming it and its cause (#2988)."""

from pathlib import Path

from test_cli_native_python_imports import verdict
from test_cli_python_held_route import tree


def test_store_possible_escape_emits_gap_naming_module_and_cause(
    release_core: Path, tmp_path: Path
) -> None:
    tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.facade"],
        facade="LIMIT = 7\n",
        client="import app.facade as api\napi = None\n",
    )
    frame = verdict(release_core, tmp_path)["frame"]
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    assert any(
        "possible escape via store" in window["cause"]
        and "exposed: app.facade" in window["cause"]
        for window in windows
    ), windows


def test_plain_module_attribute_load_emits_no_possible_escape_gap(
    release_core: Path, tmp_path: Path
) -> None:
    tree(
        tmp_path,
        facade_in_service=True,
        script=None,
        public=["app.facade"],
        facade="LIMIT = 7\n",
        client="import app.facade as api\nVALUE = api.LIMIT\n",
    )
    frame = verdict(release_core, tmp_path)["frame"]
    windows = frame["windows"].get("WINDOWS-ACCEPTED", [])
    assert not any("possible escape via" in window["cause"] for window in windows), windows
