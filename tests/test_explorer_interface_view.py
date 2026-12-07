# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio shows the published interfaces of the owner Target in the Interface view."""

import json
import shutil
from pathlib import Path

import pytest
from explorer_support import Browser
from studio_dataset import READY, as_target, open_studio, studio

from archkeel.cli import core_explorer_http, core_target
from archkeel.explorer_store import SnapshotIdentity

pytestmark = pytest.mark.usefixtures("studio_assets")

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "fixtures" / "archkeel-target"
REVISION = "sha256:21c9d1b186e4bbff358e0742da65f83498d5aecf764f60cdb2977fe29a8a010f"
SETTLED = f"{READY} && document.querySelectorAll('[data-component-id]').length > 3"


def _publish(tmp_path: Path, release_core: Path) -> Path:
    root = Path(shutil.copytree(FIXTURE, tmp_path / "archkeel-target"))
    contract = core_target.read_contract(root, release_core)
    snapshot = tmp_path / "target.sqlite"
    core_target.publish_target(snapshot, root, SnapshotIdentity("rev", "policy", "tree"), contract)
    return snapshot


def _select(page: Browser, component: str) -> None:
    page.evaluate(
        "{const input = document.querySelector('[aria-label=\"Find component\"]');"
        "const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;"
        "set.call(input, '');input.dispatchEvent(new Event('input', {bubbles: true}));}"
    )
    page.wait(f"document.querySelector('[data-component-id={json.dumps(component)}]') !== null")
    page.evaluate(f"document.querySelector('[data-component-id={json.dumps(component)}]').click()")


def _show_interface(page: Browser) -> None:
    page.evaluate(
        "[...document.querySelectorAll('[aria-label=\"UML diagrams\"] button')]"
        ".find(b => b.textContent === 'Interface').click()"
    )
    page.wait(f"document.querySelector('.ak-uml-title') !== null && {READY}", 60)


def _text(page: Browser, selector: str) -> str:
    return page.evaluate(f"document.querySelector({json.dumps(selector)}).innerText")


@pytest.mark.skip(
    reason="archkeel-target is marker-5, which the Core refuses (S1); S2 migrates or deletes it"
)
def test_provider_interface_shows_signature_types_and_consumers(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = _publish(tmp_path, release_core)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path / "archkeel-target", snapshot) as (page, url):
        open_studio(page, url)
        page.wait(SETTLED, 60)
        _select(page, "component:eval")
        _show_interface(page)
        board = _text(page, ".ak-uml-stage")
        assert "+ evaluate(model: &Model, hold: Option<&Reason>): Vec<Outcome>" in board
        for name in ("Model", "Reason", "Outcome", "orchestration", "publisher"):
            assert name in board
        assert "Planned interface (declared in the contract" in board
        # A complete set carries no state note.
        assert page.evaluate("document.querySelector('[data-interface-state]') === null")

        page.evaluate("document.querySelector('[aria-label=\"Evaluation, interface\"]').click()")
        page.wait("document.querySelector('.di-label')?.innerText === 'UML INTERFACE'")
        inspector = _text(page, "#selection-details")
        assert "Planned" in inspector
        assert "native.archkeel_model.model.Model" in inspector
        assert "No signature published" not in inspector
        rows = page.evaluate(
            "[...document.querySelectorAll('.di-basis')]"
            ".map(b => b.closest('li').innerText.split('\\n')[0])"
        )
        assert rows == ["orchestrationdeclared call", "publisherrequires, through (text)"]
        # The interface selection does not replace the component selection.
        assert (
            page.evaluate(
                "document.querySelector('[data-component-id=\"component:eval\"]').ariaSelected"
            )
            == "true"
        )


@pytest.mark.skip(
    reason="archkeel-target is marker-5, which the Core refuses (S1); S2 migrates or deletes it"
)
def test_public_surface_shows_with_provenance_and_is_not_an_interface(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = _publish(tmp_path, release_core)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path / "archkeel-target", snapshot) as (page, url):
        open_studio(page, url)
        page.wait(SETTLED, 60)
        _select(page, "component:model")
        _show_interface(page)
        board = _text(page, ".ak-uml-stage")
        # The published public names stay visible as a public surface, never as an interface.
        assert "model public surface" in board
        assert "assemble" in board and "owner_of" in board
        assert "This is not an interface" in board
        assert "API" not in board
        interface_cards = "document.querySelectorAll('[aria-label$=\", interface\"]').length"
        assert page.evaluate(interface_cards) == 0
        classifiers = "document.querySelectorAll('.ak-uml-classifier, .ak-uml-joint').length"
        assert page.evaluate(classifiers) == 0
        assert page.evaluate("document.querySelectorAll('.ak-uml-data-type').length") == 0
        page.evaluate("document.querySelector('[aria-label$=\", public names\"]').click()")
        inspector = _text(page, "#selection-details")
        # The Inspector keeps the public names with the contract file that declares them.
        assert "PROVIDED PUBLIC OPERATIONS" in inspector.upper()
        assert "assemble" in inspector and "owner_of" in inspector
        assert "Declared by the public list of" in inspector
        assert "not an interface" in inspector
        assert "eval" in inspector
        assert "UML INTERFACE" not in inspector.upper().replace("UML INTERFACE DETAIL", "")
        assert "PROVIDED INTERFACES" not in inspector.upper()
        assert "Proposed" not in inspector


@pytest.mark.skip(
    reason="archkeel-target is marker-5, which the Core refuses (S1); S2 migrates or deletes it"
)
def test_component_without_a_published_interface_shows_none(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = _publish(tmp_path, release_core)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path / "archkeel-target", snapshot) as (page, url):
        open_studio(page, url)
        page.wait(SETTLED, 60)
        button = (
            "[...document.querySelectorAll('[aria-label=\"UML diagrams\"] button')]"
            ".find(b => b.textContent === 'Interface')"
        )
        # The system root declares no public name: there is no interface to open.
        _select(page, "component:system")
        assert page.evaluate(f"[{button}.disabled, {button}.title]") == [
            True,
            "Select a component that declares public names.",
        ]
        # `studio` has public names, no declared interface and no consumer: only the public surface
        # is drawn, without a type, a signature or a "provided interfaces" row.
        _select(page, "component:studio")
        _show_interface(page)
        board = _text(page, ".ak-uml-stage")
        assert "Public names declared in the contract. This is not an interface" in board
        assert "Proposed" not in board
        assert page.evaluate("document.querySelectorAll('.ak-uml-data-type').length") == 0
        assert "PROVIDED INTERFACES" not in _text(page, "#selection-details")
        # The contract publishes its UML and lists no interface here: the set is empty.
        assert (
            page.evaluate(
                "document.querySelector('.ak-uml-board [data-interface-state]')"
                "?.dataset.interfaceState"
            )
            == "empty"
        )
        assert "No interface is declared." in _text(page, ".ak-uml-board")
