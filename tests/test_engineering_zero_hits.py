# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that a component filter keeps the proof of zero hits, and the rule rationale (Q20, Q21)."""

import json
from pathlib import Path

import pytest
from core_support import HONEST, case_root
from test_cli_core_only_scan import command
from test_explorer_review_query import scan_repo
from test_scoped_file_limits import configure

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint


def test_frame_publishes_the_file_denominator_before_the_warning_filter(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
        for rule in ("SIZE-WARN", "SIZE-MEASURE"):
            group = frame["engineering"][rule]
            assert group["files"]["selected"] == group["files"]["read"] == 2
            files = group["files"]
            assert sum(files["by_component"].values()) + files["unattributed"] == files["read"]
        assert frame["engineering"]["SIZE-WARN"]["sites"] == []
        assert len(frame["engineering"]["SIZE-MEASURE"]["sites"]) == 2


def test_unreadable_file_is_selected_but_not_read(release_core: Path) -> None:
    with case_root(HONEST) as root:
        configure(root)
        (root / "extra").mkdir()
        (root / "extra/x.css").write_bytes(b"\xff")
        files = json.loads(command(release_core, root, "--json").stdout)["frame"]["engineering"][
            "SIZE-WARN"
        ]["files"]
        assert (files["selected"], files["read"]) == (3, 2)


def test_component_filter_keeps_coverage_and_rationale(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with case_root(HONEST) as root:
        configure(root)
        snap, identity = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
        current, digests = unpack_fingerprint(identity)

        def rows(component: str) -> dict:
            args = {"view": "contract", "section": "engineering", "rule": "SIZE-WARN"}
            return query(
                snap,
                root,
                "engineering_review",
                args | {"component": component},
                current=current,
                digests=digests,
            )

        everywhere = rows("")["items"][0]
        assert everywhere["complete"] and everywhere["files_selected"] == 2
        assert "component_files" not in everywhere
        page = rows("a")
        (row,) = page["items"]
        assert row["kind"] == "engineering coverage" and row["complete"]
        assert (row["files_selected"], row["files_read"]) == (2, 2)
        assert row["component_files"] == 1
        assert row["files_unattributed"] == 0 and row["component_proven"] is True
        assert "files_by_component" not in row
        assert page["rationales"] == {"SIZE-WARN": "Limit physical lines."}
        # An absent component is an error, not a zero.
        with pytest.raises(ValueError, match="component"):
            rows("ghost")


def test_unowned_file_keeps_the_component_count_unproven(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with case_root(HONEST) as root:
        configure(root)
        (root / "extra").mkdir()
        (root / "extra/style.css").write_text("body {}\n")
        frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
        files = frame["engineering"]["SIZE-WARN"]["files"]
        assert (files["selected"], files["read"], files["unattributed"]) == (3, 3, 1)
        assert "1 without one owner" in command(release_core, root, "--text").stdout
        snap, identity = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
        current, digests = unpack_fingerprint(identity)
        args = {"view": "contract", "section": "engineering", "rule": "SIZE-WARN", "component": "a"}
        items = query(snap, root, "engineering_review", args, current=current, digests=digests)[
            "items"
        ]
        # The hold stays beside the coverage row, and the component count is a lower bound.
        assert [i["kind"] for i in items] == ["engineering coverage", "engineering hold"]
        assert items[0]["files_unattributed"] == 1 and items[0]["component_proven"] is False
        assert not items[0]["complete"]
