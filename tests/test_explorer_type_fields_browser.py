# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A type page names its fields when the scan publishes them, and says so when it does not."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import pytest
from explorer_support import browser
from studio_dataset import READY

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


def _type(name: str, **more: Any) -> dict[str, Any]:
    return {
        "id": name,
        "kind": "class",
        "module": "pkg.api",
        "qualified_name": f"pkg.api.{name}",
        "evidence_ids": [],
        "language": "rust",
        **more,
    }


def _type_page(tmp_path: Path, name: str, symbols: list[dict[str, Any]]) -> str:
    (tmp_path / "src").mkdir(parents=True)
    (tmp_path / "src/api.py").write_text("pass\n")
    topology = {
        "version": 1,
        "components": [{"id": "core", "name": "Core", "parent": None}],
        "modules": [{"name": "pkg.api", "component": "core", "path": "src/api.py"}],
        "edges": [],
        "explorer": [{"language": "rust", "symbols": symbols}],
    }
    snapshot = tmp_path / "types.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                page.wait((card % "component:core") + " !== null")
                page.evaluate((card % "component:core") + ".focus()")
                page.press("Enter")
                module = "document.querySelector('[data-id=\"module:pkg.api\"] .ak-wb-card-button')"
                page.wait(module + " !== null")
                page.evaluate(module + ".focus()")
                page.press("Enter")
                target = card % f"definition:{name}"
                page.wait(target + " !== null")
                page.evaluate(target + ".click()")
                heading = "document.querySelector('#selection-details h2')?.textContent"
                page.wait(f"{heading} === {name!r}")
                return str(page.evaluate("document.querySelector('#selection-details').innerText"))
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_a_type_without_published_fields_says_so(tmp_path: Path) -> None:
    text = _type_page(tmp_path, "Plain", [_type("Plain")])
    assert "Fields: not published" in text, text


def test_a_type_with_published_fields_names_them(tmp_path: Path) -> None:
    shaped = _type("Shaped", property_names=["alpha", "beta"], members_complete=True)
    text = _type_page(tmp_path, "Shaped", [shaped])
    assert "Fields: alpha, beta" in text and "Fields: not published" not in text, text
    incomplete = _type("Partial", property_names=["alpha"], members_complete=False)
    text = _type_page(tmp_path / "second", "Partial", [incomplete])
    assert "Fields: alpha" in text and "the list is incomplete" in text, text
