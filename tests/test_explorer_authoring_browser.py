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
import threading
from pathlib import Path

import pytest
from explorer_authoring import git_diff, git_diff_files, studio_editor
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.exchange.core_contract import apply_edit, read_tree
from archkeel.explorer.mcp import server as explorer_mcp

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
            added = [
                line
                for line in git_diff(scan.root).splitlines()
                if line.startswith("+") and not line.startswith("+++")
            ]
            assert len(added) == 1
            assert '"responsibilities": ["Own this directory.", "Hold the value."]' in added[0]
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
        assert read_tree(scan.root, release_core)["revision"][:12] in shown


@pytest.mark.usefixtures("studio_assets")
def test_an_interface_is_edited_and_a_dependency_with_an_operation_is_added(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-if-select", "api")
            editor.fill("ce-op-name", "stored")
            editor.fill("ce-op-params", "key: text")
            editor.fill("ce-op-returns", "integer")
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
                "parameters": [{"name": "key", "type": "text"}],
                "returns": "integer",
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
            loaded = read_tree(scan.root, release_core)["revision"]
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


@pytest.mark.usefixtures("studio_assets")
def test_a_failure_before_the_write_says_not_saved_and_keeps_the_draft(
    release_core: Path, tmp_path: Path
) -> None:
    """An edit over the bound of the Writer is never sent: the shell answers could_not_run."""
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as ed:
            ed.fill("ce-component", "b")
            ed.fill("ce-resp-text", "x" * 524_300)
            ed.press("ce-resp-add")
            ed.save()
            assert ed.refusal_kind() == "failed"
            assert ed.text("ce-refusal").startswith("Not saved. The edit did not run")
            assert ed.text("ce-state").startswith("Not saved")
            assert ed.pending().startswith("1 pending"), "the draft stays unsaved"
            assert git_diff_files(scan.root) == []


@pytest.mark.usefixtures("studio_assets")
def test_a_writer_that_cannot_run_is_unknown_until_the_disk_is_read_and_claims_nothing(
    release_core: Path, tmp_path: Path
) -> None:
    """The core binary is gone: the shell cannot say whether a write happened, and the disk
    cannot be read either. Studio says so and keeps the draft."""
    holder = {"core": release_core}
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        profile = tmp_path / "profile"
        with studio_editor(scan, release_core, profile, lambda: holder["core"]) as ed:
            ed.fill("ce-component", "b")
            ed.fill("ce-resp-text", "Never written.")
            ed.press("ce-resp-add")
            holder["core"] = tmp_path / "no-such-core"
            ed.save()
            assert ed.refusal_kind() == "lost"
            assert "cannot be read now" in ed.text("ce-refusal")
            assert ed.text("ce-state").startswith("Unknown")
            assert "Not saved" not in ed.text("ce-refusal") and "was saved" not in ed.text(
                "ce-state"
            )
            assert ed.pending().startswith("1 pending")
            assert git_diff_files(scan.root) == []
            holder["core"] = release_core
            ed.press("ce-reload")
            ed.wait("document.getElementById('ce-revision') !== null")


@pytest.mark.usefixtures("studio_assets")
def test_a_lost_answer_after_the_writer_ran_reads_the_disk_and_never_claims_saved(
    release_core: Path, tmp_path: Path
) -> None:
    """The Writer ran and the answer never arrived: Studio reads the disk and says it is unknown."""
    drop = (
        "(() => { const real = window.fetch.bind(window);"
        " window.fetch = async (url, init) => {"
        "  if (String(url).includes('/contract/edit')) {"
        "    await real(url, init); throw new TypeError('Failed to fetch'); }"
        "  return real(url, init); }; })()"
    )
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.page.evaluate(drop)
            editor.fill("ce-component", "b")
            editor.fill("ce-resp-text", "Written, answer lost.")
            editor.press("ce-resp-add")
            editor.save()
            assert editor.refusal_kind() == "lost"
            shown = editor.text("ce-refusal")
            assert shown.startswith("Unknown whether this edit was saved")
            assert "saved." not in editor.text("ce-state").lower().replace("unknown", "")
            assert editor.text("ce-state").startswith("Unknown")
            assert editor.pending().startswith("1 pending"), "the draft is kept"
            # The disk is read: the file did change, and the editor lists it.
            assert git_diff_files(scan.root) == [B]
            assert "Written, answer lost." in editor.page.evaluate(
                "document.querySelector('.design-review').innerText"
            )
            assert editor.page.evaluate("document.getElementById('ce-save').disabled")
            assert read_tree(scan.root, release_core)["revision"][:12] in shown


@pytest.mark.usefixtures("studio_assets")
def test_a_saved_edit_makes_the_old_result_historical_and_the_new_one_a_draft_of_its_revision(
    release_core: Path, tmp_path: Path
) -> None:
    gate = threading.Event()
    digest = lambda: digest()  # noqa: E731
    kind = "document.getElementById('verification-kind')?.dataset.kind"
    shown = "document.getElementById('verification-draft')?.dataset.revision"
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile", gate=gate) as ed:

            def digest() -> str:
                return ed.page.evaluate(
                    "document.getElementById('ce-revision').dataset.architecture"
                )

            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.wait(f"{kind} === 'current'")
            before = ed.page.evaluate(shown)
            assert before == digest()
            assert "Draft verification" in ed.text("verification-draft")
            assert "not authorized" in ed.text("verification-draft")
            # Remove the dependency of `a` on `b`: the code still imports it, so the new run fails.
            ed.fill("ce-component", "a")
            ed.page.evaluate(
                "[...document.querySelectorAll('#ce-requires button')]"
                ".find(b => b.textContent === 'Remove b').click()"
            )
            ed.press("ce-save")
            # The scan is held: the saved edit is on disk, and the old result is historical at once.
            ed.wait("document.getElementById('ce-rescan')?.dataset.phase === 'running'")
            ed.wait(f"{kind} === 'historical'")
            assert ed.page.evaluate(shown) == before, "the old result still names the old revision"
            assert "not proven to match the tree" in ed.text("verification-kind")
            gate.set()
            ed.wait("document.getElementById('ce-rescan')?.dataset.phase === 'done'")
            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.wait(f"{kind} === 'current' && {shown} !== {json.dumps(before)}")
            after = ed.page.evaluate(shown)
            assert after == digest()
            assert after == read_tree(scan.root, release_core)["architecture_revision"]
            status = ed.page.evaluate(
                "document.getElementById('verification-status')?.dataset.status"
            )
            assert status == "FAIL"
            ed.page.evaluate("document.getElementById('verification').open = true")
            assert "Draft verification of revision" in ed.text("verification-draft")
            assert "not authorized" in ed.text("verification-draft")
            assert "not established by ArchKeel" in ed.text("verification-draft")
            assert "authorized." not in ed.text("verification-draft").replace("not authorized.", "")
            # The revision of the editor is the one that the command line reads.
            assert read_tree(scan.root, release_core)["revision"][:12] in ed.text("ce-revision")


@pytest.mark.usefixtures("studio_assets")
def test_a_layout_only_edit_moves_the_writer_revision_and_not_the_architecture_revision(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        before = read_tree(scan.root, release_core)
        layout = {"op": "set_layout", "positions": [{"id": "a", "x": 1.0, "y": 2.0}]}
        done = apply_edit(scan.root, release_core, before["revision"], layout)
        assert done.applied, done
        after = read_tree(scan.root, release_core)
        assert after["revision"] != before["revision"], "placement is part of the Writer revision"
        assert after["architecture_revision"] == before["architecture_revision"]
        # The frame names the architecture revision: the layout does not change what it evaluated.
        with _explore_scan(release_core, tmp_path / "cache2", scan.root) as again:
            named = again.ask("verification")["verification"]["revision"]["contract_revision"]
        assert named == before["architecture_revision"]


@pytest.mark.usefixtures("studio_assets")
def test_a_change_during_the_scan_labels_the_result_with_the_revision_that_the_core_evaluated(
    release_core: Path, tmp_path: Path
) -> None:
    after_scan, scanned = threading.Event(), threading.Event()
    shown = "document.getElementById('verification-draft')?.dataset.revision"
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(
            scan, release_core, tmp_path / "profile", after_scan=after_scan, scanned=scanned
        ) as ed:
            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.fill("ce-component", "b")
            ed.fill("ce-resp-text", "Evaluated.")
            ed.press("ce-resp-add")
            ed.press("ce-save")
            ed.wait("document.getElementById('ce-rescan')?.dataset.phase === 'running'")
            assert scanned.wait(60)
            evaluated = read_tree(scan.root, release_core)
            # The scan has run on this revision. Another writer saves before the result is served.
            other = {"op": "add_responsibility", "component": "b", "text": "Later."}
            assert apply_edit(scan.root, release_core, evaluated["revision"], other).applied
            later = read_tree(scan.root, release_core)
            assert later["architecture_revision"] != evaluated["architecture_revision"]
            after_scan.set()
            ed.wait("document.getElementById('ce-rescan')?.dataset.phase === 'done'")
            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.wait(f"{shown} === {json.dumps(evaluated['architecture_revision'])}")
            assert ed.page.evaluate(shown) != later["architecture_revision"]
            ed.page.evaluate("window.dispatchEvent(new Event('focus'))")
            # A clean draft refreshes automatically. The change warning can disappear
            # before the browser samples it. Verification must stay on the evaluated tree.
            loaded = "document.getElementById('ce-revision')?.dataset.revision"
            ed.wait(f"{loaded} === {json.dumps(later['revision'])}")
            assert ed.page.evaluate(shown) == evaluated["architecture_revision"]


@pytest.mark.usefixtures("studio_assets")
def test_a_child_edit_and_a_rescan_show_the_full_revision_that_the_cli_and_mcp_read(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    shown = "document.getElementById('verification-draft')?.dataset.revision"
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as ed:
            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.wait(f"({shown} ?? '') !== ''")
            first = ed.page.evaluate(shown)
            ed.fill("ce-component", "b")
            ed.fill("ce-resp-text", "A child edit.")
            ed.press("ce-resp-add")
            ed.save()
            ed.page.evaluate("document.getElementById('studio-more').open = true")
            ed.page.evaluate("document.getElementById('verification').open = true")
            ed.wait(f"({shown} ?? '') !== '' && {shown} !== {json.dumps(first)}")
            evaluated = ed.page.evaluate(shown)
            # The whole value, 64 characters, as the CLI and MCP read it: no prefix compare.
            tree = read_tree(scan.root, release_core)
            assert len(evaluated) == 64 and evaluated == tree["architecture_revision"]
            assert tree["revision"].startswith(evaluated)
            registered: dict[str, object] = {}

            class Server:
                def tool(self, operation: object) -> None:
                    registered[operation.__name__] = operation

            explorer_mcp._contract_tools(Server(), scan.root, mode="live_part")
            assert registered["contract_revision"]()["revision"] == tree["revision"]
            assert read_tree(scan.root, release_core)["revision"] == tree["revision"]
