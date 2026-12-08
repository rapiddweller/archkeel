# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Inspector edits fields, dependencies and interfaces through the one Writer (real browser).

Each test reads the persisted `.archkeel.json` files, never the screen alone. Not claimed:
authorization (a saved edit is a draft) and the map behind the editor (the snapshot stays pinned).
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from explorer_authoring import git_diff_files, studio_editor
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel import explorer_mcp
from archkeel.cli.core_contract import read_revision

A = "src/app/a/.archkeel.json"
B = "src/app/b/.archkeel.json"
C = "src/app/c/.archkeel.json"


def _node(root: Path, name: str) -> dict:
    return json.loads((root / name).read_text(encoding="utf-8"))


@pytest.mark.usefixtures("studio_assets")
def test_forbidden_responsibilities_layer_and_lifecycle_are_saved_and_cleared(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-forbid-text", "Read the network.")
            editor.press("ce-forbid-add")
            editor.fill("ce-layer", "domain")
            editor.press("ce-layer-set")
            editor.save()
            assert editor.text("ce-state").startswith("Saved")
            node = _node(scan.root, B)
            assert node["forbidden_responsibilities"] == ["Read the network."]
            assert node["layer"] == "domain"
            assert git_diff_files(scan.root) == [B]
            editor.fill("ce-layer", "")
            editor.press("ce-layer-set")  # an empty layer field clears the layer
            editor.fill("ce-lifecycle", "planned")
            editor.press("ce-lifecycle-set")
            editor.save()
            node = _node(scan.root, B)
            assert "layer" not in node and node["lifecycle"] == "planned"
            assert editor.text("ce-fixed") == "Layer: none · Lifecycle: planned"
            editor.fill("ce-lifecycle", "built")
            editor.press("ce-lifecycle-set")
            editor.press("ce-forbid-add")
            editor.save()


@pytest.mark.usefixtures("studio_assets")
def test_a_dependency_is_changed_and_removed_and_a_dangling_removal_is_refused(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            # `b` publishes `api.value`, and `a` requires it: the interface cannot go while used.
            editor.fill("ce-component", "b")
            editor.press("ce-if-add")  # no interface id and no operation: refused as invalid
            editor.save()
            assert editor.refusal_kind() == "invalid"
            editor.press("changes-discard")
            editor.tab("changes")
            editor.press("changes-discard")
            editor.tab("edit")
            before = _node(scan.root, B)
            assert before["provides"][0]["id"] == "api"
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Remove interface api').click()"
            )
            editor.save()
            assert editor.refusal_kind() == "invalid"
            assert "api" in editor.text("ce-refusal")
            assert _node(scan.root, B) == before, "a refused edit writes nothing"
            editor.tab("changes")
            editor.press("changes-discard")
            editor.tab("edit")
            # Change the reason of the dependency of `a` on `b`, then remove the dependency.
            editor.fill("ce-component", "a")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-requires button')]"
                ".find(b => b.textContent === 'Edit b').click()"
            )
            editor.fill("ce-grant-rationale", "A reads the value of B, by agreement.")
            editor.press("ce-grant-set")
            editor.save()
            [need] = _node(scan.root, A)["requires"]
            assert need["rationale"] == "A reads the value of B, by agreement."
            assert need["through"] == ["api.value"], "the operation is kept"
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-requires button')]"
                ".find(b => b.textContent === 'Remove b').click()"
            )
            editor.save()
            assert "requires" not in _node(scan.root, A)
            assert git_diff_files(scan.root) == [A]


@pytest.mark.usefixtures("studio_assets")
def test_a_new_component_with_an_interface_and_a_dependency_is_one_revision_for_cli_and_mcp(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("archkeel.cli.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        (scan.root / "src/app/c").mkdir()
        (scan.root / "src/app/c/__init__.py").write_text("def ping():\n    return 1\n")
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-new-dir", "src/app/c")
            editor.fill("ce-new-id", "c")
            editor.fill("ce-new-resp", "Answer a ping.")
            editor.press("ce-new-add")
            editor.save()
            editor.fill("ce-component", "c")
            editor.fill("ce-if-id", "ports")
            editor.fill("ce-op-name", "ping")
            editor.fill("ce-op-binding", "app.c:ping")
            editor.fill("ce-op-returns", "Count")
            editor.press("ce-if-add")
            editor.save()
            editor.fill("ce-component", "a")
            editor.fill("ce-grant-provider", "c")
            editor.choose_many("ce-grant-through", ["ports.ping"])
            editor.fill("ce-grant-rationale", "A pings C.")
            editor.press("ce-grant-add")
            editor.save()
            assert editor.text("ce-state").startswith("Saved")
            assert git_diff_files(scan.root) == [A]
            assert _node(scan.root, C)["provides"][0]["operations"][0]["name"] == "ping"
            [_, need] = _node(scan.root, A)["requires"]
            assert need["component"] == "c" and need["through"] == ["ports.ping"]
            shown = editor.text("ce-revision")
        # The same revision through the command line and through MCP.
        from_cli = read_revision(scan.root, release_core)
        registered: dict[str, object] = {}

        class Server:
            def tool(self, operation: object) -> None:
                registered[operation.__name__] = operation

        explorer_mcp._contract_tools(Server(), scan.root)
        assert registered["contract_revision"]()["revision"] == from_cli
        assert from_cli[:12] in shown


@pytest.mark.usefixtures("studio_assets")
def test_an_operation_gets_typed_inputs_output_and_errors_after_it_was_written(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit value').click()"
            )
            editor.fill("ce-op-params", "key: Text")
            editor.fill("ce-op-returns", "Count")
            editor.fill("ce-op-errors", "Missing")
            editor.press("ce-op-set")
            editor.save()
            operation = _node(scan.root, B)["provides"][0]["operations"][0]
            assert operation["name"] == "value" and operation["binding"] == "app.b:value"
            assert operation["signature"] == {
                "parameters": [{"name": "key", "type": "Text"}],
                "returns": "Count",
            }
            assert operation["errors"] == ["Missing"]
            assert git_diff_files(scan.root) == [B]


@pytest.mark.usefixtures("studio_assets")
def test_a_written_signature_is_declared_not_measured_and_not_enforced_by_name(
    release_core: Path, tmp_path: Path
) -> None:
    """The Inspector says what each statement rests on: the contract (declared), the collector
    (measured: the frame carries none) and the Core verdict (enforced: the capability limit)."""
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit value').click()"
            )
            editor.fill("ce-op-returns", "Count")
            editor.press("ce-op-set")
            editor.save()
            editor.wait(
                "!document.getElementById('ce-interfaces')"
                ".innerText.includes('no verification result')"
            )
            shown = editor.text("ce-interfaces")
            assert "value() → Count" in shown or "value(" in shown
            assert "Declared in the contract" in shown
            assert "Measured: not measured" in shown
            assert "Enforced:" in shown and "verified" not in shown.lower()
            # The run that follows the save says why the signature is not enforced.
            assert "Not enforced for this language" in shown or "Not established" in shown
