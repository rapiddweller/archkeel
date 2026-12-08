# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio edits the Contract through the one Writer: real Core, real Writer, real browser.

Each edit in the Inspector is one typed Writer call, saved to the real `.archkeel.json` tree (the
`git diff` of the tree is the proof). A stale revision and an invalid edit show the named refusal
and keep the draft. Not claimed: the map behind the editor (the snapshot stays pinned; Studio shows
the new Contract in the editor, and a new scan shows it on the map).
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from explorer_authoring import git_diff, git_diff_files, studio_editor
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.cli.core_contract import apply_edit, read_revision

B = "src/app/b/.archkeel.json"
A = "src/app/a/.archkeel.json"


def _node(root: Path, name: str) -> dict:
    return json.loads((root / name).read_text(encoding="utf-8"))


@pytest.mark.usefixtures("studio_assets")
def test_an_inspector_edit_of_a_component_is_saved_to_the_tree_and_reloaded(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            first = editor.text("ce-revision")
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Hold the value.")
            editor.press("ce-resp-add")
            assert editor.pending().startswith("1 pending")
            assert git_diff_files(scan.root) == [], "a pending edit writes nothing"
            editor.tab("changes")
            assert "b: add responsibility" in editor.text("changes-pending")
            editor.tab("edit")
            editor.save()
            assert editor.pending().startswith("0 pending")
            assert editor.text("ce-revision") != first
            assert git_diff_files(scan.root) == [B]
            assert '+    "Hold the value."' in git_diff(scan.root)
            assert editor.text("ce-responsibilities").count("Hold the value.") == 1
            editor.tab("changes")
            assert "b: add responsibility" in editor.text("changes-applied")
        written = _node(scan.root, B)["responsibilities"]
        assert written[-1] == "Hold the value."
        # The page, loaded again, reads the file: one revision, the one on disk.
        with studio_editor(scan, release_core, tmp_path / "profile2") as again:
            again.fill("ce-component", "b")
            assert "Hold the value." in again.text("ce-responsibilities")
            shown = again.text("ce-revision")
        assert read_revision(scan.root, release_core)[:12] in shown


@pytest.mark.usefixtures("studio_assets")
def test_an_interface_is_edited_and_a_dependency_with_an_operation_is_added(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-if-select", "api")
            editor.fill("ce-op-name", "stored")
            editor.fill("ce-op-params", "key: Text")
            editor.fill("ce-op-returns", "Count")
            editor.press("ce-op-add")
            editor.save()
            assert git_diff_files(scan.root) == [B]
            operation = next(
                op
                for face in _node(scan.root, B)["provides"]
                for op in face["operations"]
                if op["name"] == "stored"
            )
            assert operation["signature"] == {
                "parameters": [{"name": "key", "type": "Text"}],
                "returns": "Count",
            }
            # A new interface on `a`; then `b` requires `a` through its operation.
            editor.fill("ce-component", "a")
            editor.fill("ce-if-id", "ports")
            editor.fill("ce-op-name", "ping")
            editor.fill("ce-op-binding", "app.a:ping")
            editor.fill("ce-op-params", "")
            editor.fill("ce-op-returns", "")
            editor.press("ce-if-add")
            editor.save()
            assert "ports" in editor.text("ce-interfaces")
            editor.fill("ce-component", "b")
            editor.fill("ce-op-binding", "")
            editor.fill("ce-grant-provider", "a")
            editor.choose_many("ce-grant-through", ["ports.ping"])
            editor.fill("ce-grant-rationale", "B asks A.")
            editor.press("ce-grant-add")
            editor.tab("changes")
            assert "require a through ports.ping" in editor.text("changes-pending")
            editor.tab("edit")
            editor.save()
            assert editor.refusal_kind() == "None", editor.text("ce-refusal")
            assert git_diff_files(scan.root) == [A, B]
            need = next(n for n in _node(scan.root, B)["requires"] if n["component"] == "a")
            assert need["rationale"] == "B asks A." and need["through"] == ["ports.ping"]
            assert "ports.ping" in editor.text("ce-requires")


@pytest.mark.usefixtures("studio_assets")
def test_a_stale_revision_shows_the_conflict_and_the_current_revision_and_keeps_the_draft(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Studio edit.")
            editor.press("ce-resp-add")
            # Another writer moves the Contract first, from the revision that Studio loaded.
            loaded = read_revision(scan.root, release_core)
            other = {"op": "add_responsibility", "component": "b", "text": "Other writer."}
            moved = apply_edit(scan.root, release_core, loaded, other)
            assert moved.applied
            editor.save()
            assert (
                editor.page.evaluate("document.getElementById('ce-refusal').dataset.kind")
                == "conflict"
            )
            shown = editor.text("ce-refusal")
            assert moved.revision is not None and moved.revision[:12] in shown
            assert editor.pending().startswith("1 pending"), "the draft is kept"
        written = _node(scan.root, B)["responsibilities"]
        assert "Other writer." in written and "Studio edit." not in written


@pytest.mark.usefixtures("studio_assets")
def test_an_invalid_edit_shows_the_reason_and_writes_nothing(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-if-id", "extra")
            editor.fill("ce-op-name", "not a name")
            editor.press("ce-if-add")
            editor.save()
            assert (
                editor.page.evaluate("document.getElementById('ce-refusal').dataset.kind")
                == "invalid"
            )
            assert "The Contract would be invalid." in editor.text("ce-refusal")
            assert git_diff_files(scan.root) == []
            assert editor.pending().startswith("1 pending")
