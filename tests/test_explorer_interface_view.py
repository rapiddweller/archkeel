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
        # v6 has no text `through`: a grant names `api.evaluate`, so the publisher is a consumer of
        # the declared `api` interface of eval (checked below), not of the planned UML interface.
        assert rows == ["orchestrationdeclared call"]
        # The interface selection does not replace the component selection.
        assert (
            page.evaluate(
                "document.querySelector('[data-component-id=\"component:eval\"]').ariaSelected"
            )
            == "true"
        )
        page.evaluate("document.querySelector('[aria-label=\"api, interface\"]').click()")
        page.wait("document.querySelector('.di-label')?.innerText === 'UML INTERFACE'")
        consumers = _text(page, "#selection-details")
        for consumer in ("publisher", "orchestration"):
            assert (
                f"{consumer}declared grant (provider, interface and operation exist)" in consumers
            )


def test_published_operations_show_as_the_declared_interface_without_invented_types(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """v6 has no `public` list: the operations of `provides` are the interface (AD-3405)."""
    snapshot = _publish(tmp_path, release_core)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path / "archkeel-target", snapshot) as (page, url):
        open_studio(page, url)
        page.wait(SETTLED, 60)
        _select(page, "component:model")
        _show_interface(page)
        board = _text(page, ".ak-uml-stage")
        assert "«interface»" in board and "not verified" in board
        assert "+ assemble · signature not declared" in board
        assert "+ owner_of · signature not declared" in board
        assert "public surface" not in board
        assert page.evaluate("document.querySelectorAll('.ak-uml-data-type').length") == 0
        page.evaluate("document.querySelector('[aria-label=\"api, interface\"]').click()")
        inspector = _text(page, "#selection-details")
        assert "UML INTERFACE" in inspector.upper()
        assert "assemble" in inspector and "owner_of" in inspector
        assert "No signature published" in inspector and "No data types published" in inspector
        assert "eval" in inspector
        assert "Proposed" not in inspector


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
        # The system root provides nothing: there is no interface to open.
        _select(page, "component:system")
        assert page.evaluate(f"[{button}.disabled, {button}.title]") == [
            True,
            "Select a component that declares public names.",
        ]
        # `studio` provides one operation and has no UML interface and no consumer: only the
        # declared `api` interface is drawn, without a type, a signature or a consumer.
        _select(page, "component:studio")
        _show_interface(page)
        board = _text(page, ".ak-uml-stage")
        assert "+ studio · signature not declared" in board
        assert "Proposed" not in board
        assert page.evaluate("document.querySelectorAll('.ak-uml-data-type').length") == 0
        listed = _text(page, "#selection-details")
        assert "PROVIDED INTERFACES" in listed and "1 operation" in listed
