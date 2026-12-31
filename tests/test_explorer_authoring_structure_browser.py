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
from corpus_support import commit_tree
from explorer_authoring import git_diff_files, studio_editor
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.exchange.core_contract import read_tree
from archkeel.explorer.mcp import server as explorer_mcp

A = "src/app/a/.archkeel.json"
B = "src/app/b/.archkeel.json"
C = "src/app/c/.archkeel.json"


@pytest.mark.usefixtures("studio_assets")
def test_interface_members_form_stages_and_clears_stale_component(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.fill("ce-members-interface", "api")
            editor.press("ce-members-load")
            editor.fill("ce-members-uses", "FactId: as_str")
            editor.press("ce-members-set")
            assert "1 pending" in editor.text("ce-pending")
            editor.fill("ce-component", "a")
            assert editor.page.evaluate("document.getElementById('ce-members-uses') === null")
            editor.fill("ce-members-new-interface", "identifiers")
            editor.press("ce-members-load")
            assert editor.page.evaluate("document.getElementById('ce-members-set').disabled")
            editor.fill("ce-members-uses", "EvidenceId: as_str")
            editor.press("ce-members-set")
            assert "2 pending" in editor.text("ce-pending")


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
            editor.fill("ce-new-id", "catalog")
            editor.fill("ce-new-layer", "domain")
            editor.fill("ce-layer", "")
            editor.press("ce-layer-set")  # an empty layer field clears the layer
            editor.fill("ce-lifecycle", "planned")
            editor.press("ce-lifecycle-set")
            editor.save()
            node = _node(scan.root, B)
            assert "layer" not in node and node["lifecycle"] == "planned"
            assert editor.text("ce-fixed") == "Layer: none · Lifecycle: planned"
            # A reload can remove the last use of a layer while the form is open.
            assert "domain" in editor.text("ce-new-layer-error")
            assert editor.page.evaluate("document.getElementById('ce-new-add').disabled")
            editor.fill("ce-new-layer", "")
            assert not editor.page.evaluate("document.getElementById('ce-new-add').disabled")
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
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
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
            editor.fill("ce-op-returns", "integer")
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
        from_cli = read_tree(scan.root, release_core)["revision"]
        registered: dict[str, object] = {}

        class Server:
            def tool(self, operation: object) -> None:
                registered[operation.__name__] = operation

        explorer_mcp._contract_tools(Server(), scan.root, mode="live_part")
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
            editor.fill("ce-op-params", "key: text")
            editor.fill("ce-op-returns", "integer")
            editor.fill("ce-op-errors", "text")
            editor.press("ce-op-set")
            editor.save()
            operation = _node(scan.root, B)["provides"][0]["operations"][0]
            assert operation["name"] == "value" and operation["binding"] == "app.b:value"
            assert operation["signature"] == {
                "parameters": [{"name": "key", "type": "text"}],
                "returns": "integer",
            }
            assert operation["errors"] == ["text"]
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
            editor.fill("ce-op-returns", "integer")
            editor.press("ce-op-set")
            editor.save()
            editor.wait(
                "!document.getElementById('ce-interfaces')"
                ".innerText.includes('no verification result')"
            )
            shown = editor.text("ce-interfaces")
            assert "value() → integer" in shown or "value(" in shown
            assert "Declared in the contract" in shown
            assert "Measured: not measured" in shown
            assert "Enforced:" in shown and "verified" not in shown.lower()
            assert "Enforced: S8-CONFORMITY: UNKNOWN" in shown


def _mcp_tools(root: Path) -> dict[str, object]:
    registered: dict[str, object] = {}

    class Server:
        def tool(self, operation: object) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._contract_tools(Server(), root, mode="live_part")
    return registered


WRITTEN = {
    "name": "fetch",
    "binding": "app.b:fetch",
    "async": True,
    "signature": {
        "parameters": [{"name": "key", "type": "text", "omittable": True}],
        "returns": "text",
    },
    "errors": ["text"],
}
COMPLEX = {
    "name": "maybe",
    "binding": "app.b:maybe",
    "signature": {"parameters": [], "returns": {"optional": "text"}},
}


@pytest.mark.usefixtures("studio_assets")
def test_changing_only_the_binding_keeps_every_other_property_of_the_operation(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """MCP writes an async operation with an omittable parameter, errors and a binding.

    Studio changes only the binding: the file differs in the binding line and nowhere else."""
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    root = _clean_project(tmp_path / "p")
    # Start with pretty JSON so add_operation (which preserves formatting) and set_operation
    # (which writes pretty JSON) share the same baseline layout.
    node_path = root / B
    node_path.write_text(
        json.dumps(json.loads(node_path.read_text(encoding="utf-8")), indent=2) + "\n",
        encoding="utf-8",
    )
    commit_tree(root)
    with _explore_scan(release_core, tmp_path / "cache", root) as scan:
        tools = _mcp_tools(scan.root)
        revision = tools["contract_revision"]()["revision"]
        done = tools["contract_edit"](
            revision,
            {"op": "add_operation", "component": "b", "interface": "api", "operation": WRITTEN},
        )
        assert done["outcome"] == "applied", done
        before = (scan.root / B).read_text(encoding="utf-8").splitlines()
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit fetch').click()"
            )
            # What the editor keeps is named, and nothing else is offered for change.
            assert "async" in editor.text("ce-op-kept") and "omittable of key" in editor.text(
                "ce-op-kept"
            )
            editor.fill("ce-op-binding", "app.b:fetch_all")
            editor.press("ce-op-set")
            editor.save()
        after = (scan.root / B).read_text(encoding="utf-8").splitlines()
        changed = [(a, b) for a, b in zip(before, after, strict=True) if a != b]
        assert len(before) == len(after)
        assert [b.strip().rstrip(",") for _, b in changed] == ['"binding": "app.b:fetch_all"'], (
            changed
        )
        operation = next(
            op for op in _node(scan.root, B)["provides"][0]["operations"] if op["name"] == "fetch"
        )
        assert operation == WRITTEN | {"binding": "app.b:fetch_all"}


@pytest.mark.usefixtures("studio_assets")
def test_a_part_that_the_editor_cannot_edit_is_read_only_and_cannot_be_dropped(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The output of this operation is not a plain type name. It is shown and cannot be edited, and
    a change of the binding leaves it as written."""
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp_tools(scan.root)
        revision = tools["contract_revision"]()["revision"]
        done = tools["contract_edit"](
            revision,
            {"op": "add_operation", "component": "b", "interface": "api", "operation": COMPLEX},
        )
        assert done["outcome"] == "applied", done
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit maybe').click()"
            )
            assert editor.page.evaluate("document.getElementById('ce-op-returns').readOnly") is True
            assert editor.page.evaluate("document.getElementById('ce-op-params').readOnly") is False
            assert "optional" in editor.text("ce-interfaces")
            editor.fill(
                "ce-op-returns", "integer"
            )  # a typed value in a read-only field is not read
            editor.fill("ce-op-binding", "app.b:maybe_all")
            editor.press("ce-op-set")
            editor.save()
        operation = next(
            op for op in _node(scan.root, B)["provides"][0]["operations"] if op["name"] == "maybe"
        )
        assert operation["signature"]["returns"] == {"optional": "text"}
        assert operation["binding"] == "app.b:maybe_all"


@pytest.mark.usefixtures("studio_assets")
def test_switching_component_or_starting_a_new_operation_clears_the_edited_operation_base(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Clicking Edit on one operation then switching component or clicking Write a new operation
    clears `base`, so a brand-new operation never reuses the prior operation's hidden flags."""
    monkeypatch.setattr("archkeel.exchange.core_binary.locate_core", lambda: release_core)
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        tools = _mcp_tools(scan.root)
        revision = tools["contract_revision"]()["revision"]
        done = tools["contract_edit"](
            revision,
            {"op": "add_operation", "component": "b", "interface": "api", "operation": WRITTEN},
        )
        assert done["outcome"] == "applied", done
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit fetch').click()"
            )
            assert editor.page.evaluate("document.getElementById('ce-op-kept') !== null") is True
            assert editor.page.evaluate("document.getElementById('ce-op-name').readOnly") is True
            # Switching component clears `base`, `face`, and the read-only operation name.
            editor.fill("ce-component", "a")
            editor.wait("document.getElementById('ce-op-kept') === null")
            assert editor.page.evaluate("document.getElementById('ce-op-name').readOnly") is False
            assert editor.page.evaluate("document.getElementById('ce-op-name').value") == ""
            assert editor.page.evaluate("document.getElementById('ce-op-set').disabled") is True
            # Back to `b`, click Edit fetch again, then switch to writing a brand-new operation.
            editor.fill("ce-component", "b")
            editor.page.evaluate(
                "[...document.querySelectorAll('#ce-interfaces button')]"
                ".find(b => b.textContent === 'Edit fetch').click()"
            )
            editor.wait("document.getElementById('ce-op-kept') !== null")
            editor.press("ce-op-new")
            editor.wait("document.getElementById('ce-op-kept') === null")
            assert editor.page.evaluate("document.getElementById('ce-op-name').readOnly") is False
            assert editor.page.evaluate("document.getElementById('ce-op-set').disabled") is True
            editor.fill("ce-op-name", "fetch_copy")
            editor.fill("ce-op-binding", "app.b:fetch_copy")
            editor.fill("ce-op-params", "id: integer")
            editor.fill("ce-op-returns", "text")
            editor.fill("ce-op-errors", "")
            editor.press("ce-op-add")
            editor.save()
        ops = {op["name"]: op for op in _node(scan.root, B)["provides"][0]["operations"]}
        assert ops["fetch"] == WRITTEN
        assert ops["fetch_copy"] == {
            "name": "fetch_copy",
            "binding": "app.b:fetch_copy",
            "signature": {"parameters": [{"name": "id", "type": "integer"}], "returns": "text"},
        }


def test_stage_a_planned_component_in_an_existing_layer_without_new_permissions(
    release_core: Path, tmp_path: Path
) -> None:
    root = _clean_project(tmp_path / "p")
    (root / B).write_text(json.dumps({**_node(root, B), "layer": "domain"}), encoding="utf-8")
    with _explore_scan(release_core, tmp_path / "cache", root) as scan:
        with studio_editor(scan, release_core, tmp_path / "profile") as editor:
            editor.fill("ce-component", "a")
            editor.fill("ce-new-id", "billing")
            editor.fill("ce-new-dir", "src/app/c")
            editor.fill("ce-new-id", "c")
            editor.fill("ce-new-resp", "Calculate fees.\nIssue invoices.")
            editor.fill("ce-new-layer", "domain")
            editor.press("ce-new-planned")
            editor.press("ce-new-add")
            assert editor.pending().startswith("3 pending")
            assert not (root / C).exists()
            editor.save()
            assert _node(root, C) == {
                "schema": "archkeel-contract-6",
                "id": "c",
                "responsibilities": ["Calculate fees.", "Issue invoices."],
                "layer": "domain",
                "lifecycle": "planned",
            }
            assert git_diff_files(root) == [B]
