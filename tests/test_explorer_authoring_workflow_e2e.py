# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The authoring workflow end to end, on a real repository (`fixtures/R-authoring`).

Real Core, real Writer, real browser, no mock of a success. The steps:
1 no contract: the repository is refused by name. 2 `archkeel init` drafts the v6 tree. 3 a person
decides the rules and edits the root node by hand.
4 Studio opens the repository. 5 Studio edits two components, a public operation and the allowed
dependency. 6 save and reload. 7 the CLI and MCP read the same revision. 8 authorization is the
protected Git review: Studio shows the procedure and never claims it. 9 collect compiler facts:
PASS; Studio removes the dependency: FAIL with the import as evidence.
10 Studio adds it again and collects compiler facts: PASS.
Known limit: a typed signature makes the run UNKNOWN (`contract_hygiene_not_ported`, S8), so the
public operation of the fixture has a name and a binding and no signature. Not claimed: the
authorization itself (no executable path exists). The saved revisions are evaluated in the same
Studio session.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from contextlib import ExitStack
from pathlib import Path
from time import monotonic, sleep

import pytest
from core_support import run
from corpus_support import commit_tree
from explorer_authoring import Editor, git_diff_files, studio_editor
from explorer_support import BrowserError
from test_explorer_verification_view_browser import _explore_scan

from archkeel.cli import core_only
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_contract import read_tree
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish.prepare import _prepare_snapshot
from archkeel.explorer.snapshot.store import SnapshotIdentity

FIXTURE = Path(__file__).parents[1] / "fixtures/R-authoring"
ROOT_NODE = ".archkeel.json"
APP = "crates/app/.archkeel.json"
BASE = "crates/base/.archkeel.json"
RULES = [
    {
        "id": "ASSIGNED",
        "kind": "complete_assignment",
        "source": "crates",
        "rationale": "Every module belongs to a component.",
        "provenance": ["README.md"],
        "decided_by": "architect",
    },
    {
        "id": "REQUIRES",
        "kind": "complete_requires",
        "rationale": "Every dependency between components is declared.",
        "provenance": ["README.md"],
        "decided_by": "architect",
    },
    {
        "id": "NO-CYCLES",
        "kind": "no_component_cycles",
        "rationale": "Components do not depend on each other in a circle.",
        "provenance": ["README.md"],
        "decided_by": "architect",
    },
]


def _node(root: Path, name: str) -> dict:
    return json.loads((root / name).read_text(encoding="utf-8"))


def _verdict(core: Path, root: Path) -> tuple[str, dict]:
    _, result = run("validate", "--root", str(root))
    frame = result["frame"]
    return frame["status"], frame


def _studio_verdict(editor_scan) -> str:
    return str(editor_scan.ask("verification")["verification"]["status"])


def _show_verification(editor: Editor) -> None:
    editor.page.evaluate("document.getElementById('studio-more').open = true")
    editor.page.evaluate("document.getElementById('verification').open = true")


def _collect_compiler_facts(editor: Editor) -> None:
    button = """[...document.querySelectorAll('button')]
        .find(button => button.textContent === 'Collect compiler facts')"""
    editor.wait(f"({button})?.disabled === false")
    editor.page.evaluate(f"setTimeout(() => ({button}).click(), 0)")
    deadline = monotonic() + 5
    while True:
        try:
            editor.page.send("Page.handleJavaScriptDialog", accept=True)
            break
        except BrowserError:
            if monotonic() >= deadline:
                raise
            sleep(0.05)
    editor.wait(f"({button})?.disabled === false", timeout=60)
    _show_verification(editor)


@pytest.mark.usefixtures("studio_assets")
def test_the_authoring_workflow_from_a_repository_without_a_contract_to_pass_and_fail(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root = tmp_path / "repo"
    shutil.copytree(FIXTURE, root)
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    commit_tree(root)

    # 1. No contract: refused by name, nothing is invented.
    code, refused = run("validate", "--root", str(root))
    assert code == 2 and "frame" not in refused

    # 2. `init` drafts the tree. Every responsibility is a TODO and no grant exists.
    code, drafted = run("init", "--root", str(root))
    assert code == 0 and ROOT_NODE in drafted["files"] and APP in drafted["files"]
    assert _node(root, APP)["responsibilities"] == ["TODO"] and "requires" not in _node(root, APP)

    # 3. Install the fixture rules in the root node before opening Studio.
    document = _node(root, ROOT_NODE)
    (root / ROOT_NODE).write_text(json.dumps(document | {"rules": RULES}), encoding="utf-8")
    commit_tree(root)
    status, _ = _verdict(release_core, root)
    assert status == "FAIL", "app calls base-crate and no dependency is declared yet"

    # 4-6. Studio opens the repository; edit, save, reload.
    with _explore_scan(release_core, tmp_path / "cache", root) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "base-crate")
            editor.fill("ce-resp-text", "Publish the base value.")
            editor.press("ce-resp-add")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-responsibilities button')]"
                ".find(b => b.parentElement.textContent.startsWith('TODO')).click()"
            )
            editor.fill("ce-if-id", "api")
            editor.fill("ce-op-name", "make")
            editor.fill("ce-op-binding", "crates.base_crate:make")
            editor.press("ce-if-add")
            editor.save()
            editor.fill("ce-component", "app")
            editor.fill("ce-resp-text", "Run the base value.")
            editor.press("ce-resp-add")
            editor.save()
            editor.fill("ce-component", "app")
            editor.fill("ce-grant-provider", "base-crate")
            editor.choose_many("ce-grant-through", ["api.make"])
            editor.fill("ce-grant-rationale", "The app runs the value of the base.")
            editor.press("ce-grant-add")
            editor.save()
            assert editor.text("ce-state").startswith("Saved")
            shown = editor.text("ce-revision")
            # 8. Authorization: the exact procedure is shown, and nothing says authorized.
            assert "protected Git review" in editor.text("ce-authorize")
            assert "not authorized" in shown
    assert git_diff_files(root) == [APP, BASE]
    assert _node(root, BASE)["responsibilities"] == ["Publish the base value."]
    [need] = _node(root, APP)["requires"]
    assert need["component"] == "base-crate" and need["through"] == ["api.make"]

    # 7. The CLI and MCP read the same revision as Studio showed.
    from_cli = read_tree(root, release_core)["revision"]
    registered: dict[str, object] = {}

    class Server:
        def tool(self, operation: object) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._contract_tools(Server(), root, mode="live_part")
    assert registered["contract_revision"]()["revision"] == from_cli
    assert from_cli[:12] in shown

    # 9. Verify the saved draft: PASS. Studio removes the dependency, and the FAIL appears in the
    # same page with no restart: the save scans the saved revision again.
    commit_tree(root)
    first = _verdict(release_core, root)
    assert first[0] == "PASS"
    panel = "document.getElementById('verification-status')?.dataset.status"
    project = ProjectRoot.of(root, None)

    def collect(lease: ExitStack) -> tuple[Path, SnapshotIdentity]:
        return _prepare_snapshot(
            project, release_core, observed=False, lease=lease, collect_compiler_facts=True
        )

    with _explore_scan(release_core, tmp_path / "cache2", root) as scan:
        assert _studio_verdict(scan) == "UNKNOWN"
        with studio_editor(scan, release_core, tmp_path / "profile2", collect=collect) as editor:
            _show_verification(editor)
            editor.wait(f"{panel} === 'UNKNOWN'")
            _collect_compiler_facts(editor)
            editor.wait(f"{panel} === 'PASS'")
            editor.fill("ce-component", "app")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-requires button')]"
                ".find(b => b.textContent === 'Remove base-crate').click()"
            )
            editor.save()
            assert (
                editor.page.evaluate("document.getElementById('ce-rescan').dataset.phase") == "done"
            )
            # The code still calls base-crate, but the dependency is gone.
            _collect_compiler_facts(editor)
            editor.wait(f"{panel} === 'FAIL'")
            editor.wait("document.querySelectorAll('#verification-findings li').length > 0")
            assert "REQUIRES" in editor.content("verification-findings")
            failed_revision = editor.page.evaluate(
                "document.getElementById('verification-draft').dataset.revision"
            )
            assert failed_revision == read_tree(root, release_core)["architecture_revision"]

            # 10. Correct the dependency. The ordinary scan keeps the previous FAIL inspectable.
            editor.fill("ce-component", "app")
            editor.fill("ce-grant-provider", "base-crate")
            editor.choose_many("ce-grant-through", ["api.make"])
            editor.fill("ce-grant-rationale", "The app runs the value of the base.")
            editor.press("ce-grant-add")
            editor.save()
            _show_verification(editor)
            editor.wait(f"{panel} === 'UNKNOWN'")
            editor.wait("document.getElementById('verification-previous') !== null")
            previous = editor.content("verification-previous")
            assert previous.startswith("Previous run (historical)") and "FAIL" in previous
            assert "REQUIRES" in editor.content("verification-previous-findings")
            old = editor.page.evaluate(
                "document.querySelector('#verification-previous p').dataset.revision"
            )
            assert old == failed_revision

            _collect_compiler_facts(editor)
            editor.wait(f"{panel} === 'PASS'")
            editor.wait("document.getElementById('verification-previous') !== null")
            previous = editor.content("verification-previous")
            assert previous.startswith("Previous run (historical)")
            assert "UNKNOWN" in previous and "Current run: PASS" in previous
            new = editor.page.evaluate(
                "document.getElementById('verification-draft').dataset.revision"
            )
            assert old and new and old != new
            assert new == read_tree(root, release_core)["architecture_revision"]
    commit_tree(root)
    assert _verdict(release_core, root)[0] == "PASS"
